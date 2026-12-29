//! Small, optional mixed air formation. A role is usable only on a compatible
//! deck. Keep the visual references inside this attempt. Pixels, addresses
//! and role estimates never grant the sensor access to the pointer.
use super::{
    distance, field_portrait, json_frame, locate, pixel, selection, strategy, Card, Entry, Thumb, W,
};

#[path = "ability.rs"]
mod ability;
#[path = "cast.rs"]
mod cast;
#[path = "vanguard.rs"]
mod vanguard;

pub(super) const FIRST: u32 = 8;
pub(super) const VANGUARD: u32 = 12;
pub(super) const FINISH: u32 = VANGUARD + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Lead,
    Escort,
    Cleanup,
    Boost,
    Heal,
}
use Role::*;

// Work in proportions, so icon scale and the card's position are independent.
// This is a gate on known visual roles, not a classifier for arbitrary decks.

// Percentages on the icon only. Exclude the multiplier and the level badge.
fn palette(px: &[u8], x: usize, y: usize, w: usize) -> [u32; 9] {
    let mut bins = [0u32; 9];
    let mut n = 0;
    for row in 0..24 {
        for col in 0..24 {
            let u = x + (col + 4) * w / 32;
            let v = y + (row + 4) * w / 32;
            let [b, g, r] = pixel(px, u, v).map(i32::from);
            let bright = r.max(g).max(b);
            let dark = r.min(g).min(b);
            let cat = if bright - dark < 35 {
                if dark > 160 {
                    7
                } else {
                    8
                }
            } else if r > b + 40 && r > g + 43 {
                0
            } else if r > b + 55 && g > b + 46 && r >= g - 15 {
                1
            } else if g > r + 22 && g > b + 9 {
                2
            } else if b > r + 42 && g > r + 25 && g + 65 > b {
                3
            } else if b > r + 45 && b > g + 28 {
                4
            } else if b > g + 42 && r > g + 21 && r <= b + 15 {
                5
            } else if r > g + 61 && b > g + 22 {
                6
            } else {
                8
            };
            bins[cat] += 1;
            n += 1;
        }
    }
    bins.map(|b| (b * 100 + n / 2) / n)
}

fn resembles(role: Role, parts: [u32; 9]) -> bool {
    let [warm, gold, _green, cyan, blue, violet, pink, pale, shade] = parts;
    match role {
        Lead => blue >= 27 && gold < 14 && warm < 28 && violet < 24 && pale < 23,
        Escort => {
            (12..=43).contains(&warm) && blue + violet < 13 && shade >= 29 && cyan >= 3 && gold < 13
        }
        Cleanup => warm >= 41 && pink + violet >= 2 && gold < 18 && blue < 15 && shade < 34,
        Boost => {
            blue >= 16 && violet >= 12 && blue + violet >= 44 && warm < 13 && gold < 6 && pale >= 6
        }
        Heal => gold >= 25 && warm >= 7 && warm + gold >= 43 && blue + violet < 14 && pale >= 3,
    }
}

// Distinguish the cyan machine card with a red upper frame and a green
// selector from the pale troop on the left and the first hero on the right.
fn siege_face([red, gold, green, cyan, blue, violet, _, light, shade]: [u32; 9]) -> bool {
    (10..=30).contains(&red)
        && gold < 14
        && green >= 5
        && cyan >= 8
        && blue + violet < 10
        && light < 18
        && shade >= 25
}

#[test]
fn siege_is_not_the_neighboring_troop_or_a_hero() {
    assert!(siege_face([18, 4, 13, 17, 0, 0, 0, 9, 40]));
    assert!(!siege_face([21, 3, 0, 6, 16, 0, 0, 32, 22]));
    assert!(!siege_face([9, 4, 0, 10, 15, 21, 0, 6, 35]));
    assert!(!siege_face([24, 3, 0, 20, 1, 0, 0, 7, 44]));
}

fn pale_fourth(parts: [u32; 9]) -> bool {
    let [red, _, _, _, blue, _, _, pale, shade] = parts;
    red >= 8 && blue >= 12 && pale >= 24 && shade < 30
}

// The army panel binds the lead portrait, never the contents of the
// spell bar. Donated spells and a different spell loadout can change
// every spell position without changing any of these four troops.
pub(super) fn wide_roster(px: &[u8]) -> bool {
    resembles(Cleanup, palette(px, 426, 160, 63))
        && resembles(Escort, palette(px, 495, 160, 63))
        && resembles(Lead, palette(px, 564, 160, 63))
        && pale_fourth(palette(px, 633, 160, 63))
}

// Use the independent army review when one exists. A mismatched review
// can only remove an option, never identify a card in a new field.
pub(super) fn roster(px: &[u8]) -> u8 {
    let mut flags = 0;
    for (i, (x, y, w, role)) in [
        (426, 160, 63, Lead),
        (495, 160, 63, Escort),
        (564, 160, 63, Cleanup),
        (426, 282, 54, Boost),
        (482, 282, 54, Heal),
    ]
    .into_iter()
    .enumerate()
    {
        if resembles(role, palette(px, x, y, w)) {
            flags |= 1 << i
        }
    }
    flags
}

// Required and permitted white strokes in the visible lower-right key label.
// Values are row masks, least significant bit on the left. Stroke widths
// vary with pixel alignment. Any other pattern keeps pointer selection.
#[rustfmt::skip]
const LETTERS: [(u8, [u8; 8], [u8; 8]); 10] = [
    (b'Q', [126, 231, 227, 227, 251, 127, 126, 126], [127, 247, 243, 243, 251, 127, 126, 126]),
    (b'W', [193, 219, 219, 127, 119, 119, 0, 0], [217, 219, 251, 127, 119, 119, 2, 2]),
    (b'E', [63, 7, 7, 63, 7, 63, 63, 63], [63, 15, 63, 63, 15, 63, 63, 63]),
    (b'R', [63, 51, 51, 63, 31, 59, 51, 51], [63, 51, 51, 63, 31, 59, 51, 51]),
    (b'A', [62, 62, 54, 118, 127, 127, 99, 99], [62, 62, 118, 118, 127, 127, 99, 99]),
    (b'S', [31, 3, 3, 31, 24, 28, 7, 7], [63, 7, 7, 63, 60, 62, 15, 15]),
    (b'D', [127, 243, 195, 195, 243, 127, 127, 127], [127, 243, 227, 243, 243, 127, 127, 127]),
    (b'F', [31, 3, 3, 15, 3, 3, 3, 3], [31, 3, 3, 15, 3, 3, 3, 3]),
    (b'G', [30, 7, 3, 123, 115, 127, 124, 124], [62, 7, 3, 123, 115, 127, 126, 126]),
    (b'H', [99, 99, 127, 127, 99, 99, 99, 99], [115, 115, 127, 127, 115, 115, 115, 115]),
];

// On the default-size bar the letter ink spans nine rows. Align to the
// legend, not the role. Never infer a key from the position in the strip.
fn wide_key(px: &[u8], c: Card) -> u8 {
    if !(54..=60).contains(&c.width) || c.x + 36 >= W {
        return 0;
    }
    const STROKES: [(u8, [u16; 9]); 4] = [
        (b'Q', [254, 511, 455, 455, 455, 503, 503, 511, 254]),
        (b'W', [3264, 3535, 3567, 3566, 4094, 4094, 4030, 1854, 1854]),
        (b'E', [255, 31, 30, 254, 254, 30, 30, 254, 254]),
        (b'R', [1023, 1023, 926, 926, 1022, 510, 510, 990, 926]),
    ];
    let read = |cut: u8| {
        let ink: [u32; 9] = std::array::from_fn(|j| {
            (0..23).fold(0, |row, i| {
                row | (u32::from(
                    pixel(px, c.x + 12 + i, 524 + j)
                        .into_iter()
                        .all(|v| v >= cut),
                ) << i)
            })
        });
        let mut found = 0;
        for (code, rows) in STROKES {
            let width = 16 - rows.iter().max().unwrap().leading_zeros();
            let mask = (1u32 << width) - 1;
            let matches = (1..=10).any(|dx| {
                rows.iter()
                    .enumerate()
                    .map(|(y, &v)| (((ink[y] >> dx) & mask) ^ u32::from(v)).count_ones())
                    .sum::<u32>()
                    <= 6
            });
            if matches {
                if found != 0 {
                    return 0;
                }
                found = code;
            }
        }
        found
    };
    let key = read(184);
    if key != 0 && key == read(172) {
        key
    } else {
        0
    }
}

fn legend(px: &[u8], c: Card) -> u8 {
    if c.width > 44 {
        return wide_key(px, c);
    }
    if !(36..=44).contains(&c.width) || c.x + 27 >= W {
        return 0;
    }
    let read = |cut: u8| {
        let bands: [u16; 8] = std::array::from_fn(|j| {
            (0..16).fold(0, |row, i| {
                let on = pixel(px, c.x + 11 + i, 527 + j)
                    .into_iter()
                    .all(|v| v >= cut);
                row | (u16::from(on) << i)
            })
        });
        let mut found = 0;
        for offset in 0..=8 {
            let rows = bands.map(|r| (r >> offset) as u8);
            let at = |i: u8, j: usize| rows[j] & (1u8 << i) != 0;
            let stem = (1..=7).all(|y| at(1, y) && !at(3, y))
                && (2..=6).all(|y| !at(0, y) && at(2, y))
                && at(0, 1);
            let flat = |y: usize| rows[y] & 31 == 31;
            let turn = flat(0) && !at(0, 1) && !at(1, 1) && at(4, 1) && at(3, 3);
            let two = turn && at(0, 4) && !at(4, 4) && flat(6) && flat(7);
            let three =
                turn && !at(0, 4) && !at(1, 4) && at(4, 4) && at(0, 6) && at(1, 6) && !at(4, 7);
            let letters = LETTERS.iter().filter_map(|(key, low, high)| {
                (0..8)
                    .all(|i| rows[i] & low[i] == low[i] && rows[i] & !high[i] == 0)
                    .then_some(*key)
            });
            for key in [stem.then_some(1), two.then_some(2), three.then_some(3)]
                .into_iter()
                .flatten()
                .chain(letters)
            {
                if found != 0 && found != key {
                    return 0;
                }
                found = key;
            }
        }
        found
    };
    let key = read(184);
    if key != 0 && key == read(172) {
        key
    } else {
        0
    }
}

#[test]
fn shortcuts_need_a_clear_lower_legend() {
    let c = cell(226, 44);
    let mut px = vec![0; super::BYTES];
    for (number, rows) in [
        (1, [4, 7, 6, 6, 6, 6, 6, 6]),
        (2, [63, 48, 56, 30, 15, 63, 63, 63]),
        (3, [31, 24, 12, 30, 24, 28, 15, 15]),
        (0, [63; 8]),
        (0, [0; 8]),
    ] {
        for (y, r) in rows.iter().enumerate() {
            for x in 0..6 {
                let k = 4 * ((527 + y) * W + c.x + 14 + x);
                px[k..k + 3].fill(if r & (1 << x) != 0 { 245 } else { 0 });
            }
        }
        assert_eq!(legend(&px, c), number);
        for p in &mut px[4 * 527 * W..] {
            *p = (*p).min(179);
        }
        assert_eq!(legend(&px, c), 0);
    }
}

#[test]
fn shortcuts_follow_the_visible_label_and_fail_closed_when_it_changes() {
    let c = cell(236, 44);
    let mut px = vec![0; super::BYTES];
    let write = |p: &mut [u8], x: usize, rows: [u8; 8]| {
        for (dy, row) in rows.into_iter().enumerate() {
            for dx in 0..8 {
                let i = 4 * (W * (527 + dy) + x + dx);
                p[i..i + 3].fill(if row & (1 << dx) != 0 { 241 } else { 0 });
            }
        }
    };
    for &(key, first, last) in &LETTERS {
        write(&mut px, c.x + 12, first);
        let old = Slot::bind(&px, c);
        assert_eq!(old.shortcut(&px), key);
        write(&mut px, c.x + 12, last);
        assert_eq!(old.shortcut(&px), key);
        write(&mut px, c.x + 12, [0; 8]);
        assert_eq!(old.shortcut(&px), 0);
    }
    write(&mut px, c.x + 11, [193, 219, 219, 127, 119, 119, 0, 0]);
    let first = Slot::bind(&px, c);
    assert_eq!(first.key, b'W');
    write(&mut px, c.x + 11, [63, 7, 7, 63, 56, 60, 15, 15]);
    let other = Slot::bind(&px, c);
    assert_eq!(first.shortcut(&px), 0);
    assert_eq!(other.shortcut(&px), b'S');
    let deck = |air| Deck {
        air: Some(air),
        ..Deck::default()
    };
    assert_eq!(deck(other).confirm(&deck(first)).lead_shortcut(&px), 0);
    assert_eq!(deck(other).confirm(&deck(other)).lead_shortcut(&px), b'S');
    let side = cell(c.x + 44, 44);
    write(&mut px, side.x + 11, [63, 7, 7, 63, 56, 60, 15, 15]);
    let mut repeated = deck(other);
    repeated.bind_unique_keys(&px, &[c, side]);
    assert_eq!(repeated.lead_shortcut(&px), 0);
    let mut missing = deck(other);
    missing.bind_unique_keys(&px, &[side]);
    assert_eq!(missing.lead_shortcut(&px), 0);
    let mut unique = deck(other);
    unique.bind_unique_keys(&px, &[c]);
    assert_eq!(unique.lead_shortcut(&px), b'S');
    write(&mut px, c.x + 19, [63, 51, 51, 63, 31, 59, 51, 51]);
    assert_eq!(legend(&px, c), 0);
}

#[derive(Clone, Copy)]
struct Slot {
    origin: Card,
    face: Thumb,
    key: u8,
    header: vanguard::Header,
}

fn cell(sx: usize, pitch: usize) -> Card {
    Card {
        x: sx,
        bottom: 534,
        width: pitch.saturating_sub(4),
        error: 0,
        gap: 255,
    }
}

fn kind(px: &[u8], c: Card, role: Role) -> bool {
    if !(27..=82).contains(&c.width) || c.x < c.width / 2 + 2 || c.x + c.width / 2 + 2 >= W {
        return false;
    }
    let parts = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
    if !resembles(role, parts) {
        return false;
    }
    // Check an unlettered corner of the header. Troops and spells are
    // different rows in the army review but share one strip during a fight.
    let top = c.bottom - c.width * 5 / 4;
    let start = c.x - c.width / 2 + 4;
    let span = c.width / 3;
    (top.saturating_sub(5)..=top + 7)
        .filter(|&y| {
            let n = (start..start + span)
                .filter(|&x| {
                    let [b, g, r] = pixel(px, x, y).map(i32::from);
                    if matches!(role, Boost | Heal) {
                        b > 115 && b - g > 36 && b - r > 24 && r + 20 >= g
                    } else {
                        b > 110 && b - r >= 38 && g - r >= 18
                    }
                })
                .count();
            n * 5 >= span * 3
        })
        .count()
        >= 3
}

impl Slot {
    fn bind(px: &[u8], origin: Card) -> Self {
        Self {
            origin,
            face: field_portrait(px, origin),
            key: legend(px, origin),
            header: vanguard::Header::default(),
        }
    }
    fn shortcut(&self, px: &[u8]) -> u8 {
        if self.key != 0 && legend(px, self.origin) == self.key {
            self.key
        } else {
            0
        }
    }
    fn agrees(&self, other: &Self) -> bool {
        self.origin.x.abs_diff(other.origin.x) <= 4
            && self.origin.width.abs_diff(other.origin.width) <= 3
            && distance(&self.face, &other.face) < 59
    }
    fn describe(&self, seq: u64, px: &[u8], finish: Option<[u16; 3]>) -> String {
        let shortcut = self.shortcut(px);
        let c = self.origin;
        let live = locate(px, &self.face, c.width, Some(c));
        let selected = selection(px, c).max(selection(px, live));
        // Spending a last charge dims the card. A selection change or an
        // unrelated bright portrait cannot stand in for that transition.
        let now = field_portrait(px, c);
        let mut faded = 0;
        for (a, b) in self.face.iter().zip(now.iter()) {
            let span = |v: &[u8; 3]| v.iter().max().unwrap() - v.iter().min().unwrap();
            if span(a) > 44 && span(b) < 26 {
                faded += 1
            }
        }
        let dim = faded >= 22 && selected < 65 && distance(&self.face, &now) > 70;
        let base = json_frame(seq, live, c.width, 0, 0, selected);
        let extra = finish.map_or_else(String::new, |path| format!(r#","finish":{path:?}"#));
        format!(
            r#"{{{base},"aligned":{},"dim":{dim},"shortcut":{shortcut}{extra}}}"#,
            live.x.abs_diff(c.x) <= 6 && live.error < 104
        )
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Deck {
    air: Option<Slot>,
    extra: [Option<Slot>; 4],
    siege: Option<Slot>,
    heroes: Option<[Slot; 4]>,
    wide: bool,
}

// The compact single-row formation has four *individual* portraits between
// the siege slot and the spell pair. All four must agree, in order, across
// two scans. A different skin can disable this option. Never infer a hero
// from an empty space between troops and spells.
fn hero_face(index: usize, parts: [u32; 9]) -> bool {
    let [red, gold, green, cyan, blue, violet, _, light, shade] = parts;
    match index {
        0 => red >= 17 && blue >= 20 && cyan < 9 && gold < 12 && shade >= 18,
        1 => red >= 16 && light >= 9 && shade >= 35 && cyan + blue + violet < 12,
        2 => cyan >= 32 && blue >= 5 && red < 11 && green < 8,
        3 => violet >= 29 && green >= 7 && blue < 15 && gold < 10,
        _ => false,
    }
}

// The dark separator spans the entire HUD, including both margins. Terrain
// above it can satisfy both the full and short status-bar color tests. If the
// divider is missing or ambiguous, retain the original, wider veto region.
fn divider_samples(px: &[u8], y: usize, start: usize) -> usize {
    let light = |x, y| {
        let [b, g, r] = pixel(px, x, y).map(i32::from);
        b + 2 * g + r
    };
    (start..start + 160)
        .step_by(4)
        .filter(|&x| light(x, y - 1) - light(x, y) >= 128)
        .count()
}

fn divider_at(px: &[u8], y: usize, required: usize) -> bool {
    (0..W)
        .step_by(160)
        .all(|start| divider_samples(px, y, start) >= required)
}

// A previously measured wide row can be covered by equipment over
// the four central portraits. Match the controller's tracking rule.
fn hero_divider(px: &[u8], y: usize) -> bool {
    [0, 160, 640, 800]
        .into_iter()
        .all(|x| divider_samples(px, y, x) >= 35)
        && divider_samples(px, y, 320) + divider_samples(px, y, 480) >= 12
}

fn status_start(px: &[u8], c: Card) -> usize {
    let top = c.bottom - c.width * 5 / 4;
    let first = top.saturating_sub(9);
    let mut borders = (first + 1..=top.saturating_sub(3)).filter(|&y| divider_at(px, y, 35));
    match (borders.next(), borders.next()) {
        (Some(y), None) => y,
        _ => first,
    }
}

fn bar_green(px: &[u8], x: usize, y: usize) -> bool {
    let [b, g, r] = pixel(px, x, y);
    g > 128 && g.saturating_sub(b) > 46 && g.saturating_sub(r) > 22
}

// Count long horizontal strips above the portrait only. Green equipment,
// hotkeys, a white selection outline and a dispatch are not health evidence.
fn health_strip(px: &[u8], c: Card) -> bool {
    let half = c.width * 3 / 8;
    let top = c.bottom - c.width * 5 / 4;
    let mut previous = false;
    for y in status_start(px, c)..=top + 9 {
        let mut run = 0;
        let mut found = false;
        for x in c.x - half..=c.x + half {
            if bar_green(px, x, y) {
                run += 1;
                found |= run >= c.width / 2;
            } else {
                run = 0;
            }
        }
        if found && previous {
            return true;
        }
        previous = found;
    }
    false
}

// The interval after cleanup belongs to the vehicle. Only a gap *between*
// portraits can hide one rail. Never extrapolate past an unobserved end.
fn hero_cells(rails: &[u16], cleanup: Card, boost: Card, pitch: usize) -> Option<[Card; 4]> {
    let begin = rails.partition_point(|&x| usize::from(x) <= cleanup.x);
    let end = rails.partition_point(|&x| usize::from(x) < boost.x);
    let span = rails.get(begin..end)?;
    if !matches!(span.len(), 5 | 6) {
        return None;
    }
    let near = |w: usize, n: usize| w.abs_diff(n * pitch) <= pitch / 4;
    let left = usize::from(span[0]);
    let first = usize::from(span[1]);
    let last = usize::from(*span.last()?);
    if !near(2 * left.checked_sub(cleanup.x)?, 1)
        || !near(first.checked_sub(left)?, 1)
        || !near(last.checked_sub(first)?, 4)
        || !near(2 * boost.x.checked_sub(last)?, 1)
    {
        return None;
    }
    let mut edges = [0; 5];
    edges[0] = first;
    let mut tail = edges[1..].iter_mut();
    for pair in span[1..].windows(2) {
        let w = usize::from(pair[1].checked_sub(pair[0])?);
        if near(w, 2) {
            *tail.next()? = usize::from(pair[0]) + w / 2;
        } else if !near(w, 1) {
            return None;
        }
        *tail.next()? = usize::from(pair[1]);
    }
    // Measure the four portraits together. A noisy troop or spell pitch
    // must not move their health band. Use the same inner half-width on
    // both sides and stay within the calibrated hero scale.
    let local_pitch = (last - first) / 8 * 2;
    (tail.next().is_none() && (40..=48).contains(&local_pitch) && local_pitch.abs_diff(pitch) <= 2)
        .then(|| std::array::from_fn(|i| cell((edges[i] + edges[i + 1]) / 2, local_pitch)))
}

fn hero_strip(px: &[u8], rails: &[u16], deck: &Deck, pitch: usize) -> Option<[Slot; 4]> {
    if deck.flags() != 31 || !(40..=48).contains(&pitch) {
        return None;
    }
    let boost = deck.extra[2]?.origin;
    let cleanup = deck.extra[1]?.origin;
    let cards = hero_cells(rails, cleanup, boost, pitch)?;
    for (i, &c) in cards.iter().enumerate() {
        let key = (526..535)
            .filter(|&y| {
                (c.x + c.width / 4..=c.x + c.width / 2 + 3)
                    .filter(|&x| pixel(px, x, y).into_iter().all(|v| v >= 170))
                    .count()
                    >= 2
            })
            .count();
        if boost.x.abs_diff(c.x).abs_diff((4 - i) * pitch) > 9
            || key < 5
            || health_strip(px, c)
            || !hero_face(
                i,
                palette(px, c.x - c.width / 2, c.bottom - c.width, c.width),
            )
        {
            return None;
        }
    }
    Some(cards.map(|c| Slot {
        header: vanguard::Header::bind(px, c),
        ..Slot::bind(px, c)
    }))
}
// The wide bar has a different troop order. Match three troop headers
// and the pale fourth portrait, so a cropped first rail cannot turn the
// escort into the lead. Only the cleanup card can lack its left rail.
fn wide_troops(px: &[u8], r: &strategy::ruler::Ruler) -> Option<[Card; 3]> {
    let pitch = (usize::from(r.step_tenths) + 5) / 10;
    if !(50..=65).contains(&pitch) || r.rails.len() < 9 {
        return None;
    }
    let mut groups = r.rails.windows(4).filter_map(|rails| {
        let [a, b, c, d] = <[u16; 4]>::try_from(rails).ok()?.map(usize::from);
        if a < pitch
            || a > 3 * pitch
            || [b - a, c - b, d - c].iter().any(|&v| v.abs_diff(pitch) > 5)
        {
            return None;
        }
        let first = cell(a - pitch / 2, pitch);
        let escort = cell((a + b) / 2, pitch);
        let lead = cell((b + c) / 2, pitch);
        let fourth = cell((c + d) / 2, pitch);
        (kind(px, first, Cleanup)
            && kind(px, escort, Escort)
            && kind(px, lead, Lead)
            && pale_fourth(palette(
                px,
                fourth.x - fourth.width / 2,
                fourth.bottom - fourth.width,
                fourth.width,
            )))
        .then_some([lead, escort, first])
    });
    let group = groups.next()?;
    groups.next().is_none().then_some(group)
}

pub(super) fn wide_lead(px: &[u8], r: &strategy::ruler::Ruler) -> Option<Card> {
    Some(wide_troops(px, r)?[0])
}

// Reorder independent portraits into tactical roles. A duplicate identity,
// a gap or a live health strip prevents the whole initial binding.
fn wide_heroes(px: &[u8], slots: &[Card], lead: Card, pitch: usize) -> Option<[Slot; 4]> {
    let mut group = [None; 4];
    // A one-pixel swing in the divider can flip the red crest score.
    // Register the four observed cells to one pitch, anchored on the
    // second interior portrait. Never fill a missing portrait.
    let anchor = slots
        .iter()
        .find(|c| c.x.abs_diff(lead.x + 4 * pitch) <= pitch / 3)?
        .x;
    for n in 3..=6 {
        let x = lead.x + n * pitch;
        let mut near = slots.iter().filter(|c| c.x.abs_diff(x) <= pitch / 3);
        let measured = *near.next()?;
        let c = cell(anchor + (n - 3) * pitch - pitch, pitch);
        if near.next().is_some() || c.x.abs_diff(measured.x) > 2 || health_strip(px, c) {
            return None;
        }
        let parts = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
        let mut faces = (0..4).filter(|&i| hero_face(i, parts));
        let role = faces.next()?;
        if faces.next().is_some() || group[role].is_some() {
            return None;
        }
        group[role] = Some(Slot {
            header: vanguard::Header::bind(px, c),
            ..Slot::bind(px, c)
        });
    }
    Some([group[0]?, group[1]?, group[2]?, group[3]?])
}

impl Deck {
    pub(super) fn read(px: &[u8], r: &strategy::ruler::Ruler, lead: Card, allow: u8) -> Self {
        let pitch = (usize::from(r.step_tenths) + 5) / 10;
        if !(31..=85).contains(&pitch) || !lead.valid() || r.rails.len() < 7 || allow & 1 == 0 {
            return Self::default();
        }
        let mut slots = vec![];
        for pair in r.rails.windows(2) {
            let (l, h) = (usize::from(pair[0]), usize::from(pair[1]));
            if (h - l).abs_diff(pitch) > pitch / 4 {
                continue;
            }
            let center = (l + h) / 2;
            if center > pitch && center + pitch < W {
                slots.push(cell(center, pitch))
            }
        }
        if let Some([front, escort, cleanup]) = wide_troops(px, r) {
            if front.x.abs_diff(lead.x) > 5 || allow & 7 != 7 {
                return Self::default();
            }
            let mut candidates = slots
                .iter()
                .filter(|s| s.x > front.x + 6 * pitch && kind(px, **s, Boost));
            // Only a unique live portrait can grant boost support.
            let boost = candidates
                .next()
                .copied()
                .filter(|_| allow & 8 != 0 && candidates.next().is_none());
            let mut deck = Self {
                air: Some(Slot::bind(px, front)),
                extra: [
                    Some(Slot::bind(px, escort)),
                    Some(Slot::bind(px, cleanup)),
                    boost.map(|b| Slot::bind(px, b)),
                    None,
                ],
                heroes: wide_heroes(px, &slots, front, pitch),
                siege: slots
                    .iter()
                    .find(|c| {
                        c.x.abs_diff(front.x + 2 * pitch) <= pitch / 4
                            && siege_face(palette(
                                px,
                                c.x - c.width / 2,
                                c.bottom - c.width,
                                c.width,
                            ))
                    })
                    .map(|&c| Slot::bind(px, c)),
                wide: true,
            };
            deck.bind_unique_keys(px, &slots);
            return deck;
        }
        let Some(c) = slots
            .iter()
            .find(|c| c.x.abs_diff(lead.x) <= 5 && kind(px, **c, Lead))
        else {
            return Self::default();
        };
        let mut deck = Self {
            air: Some(Slot::bind(px, *c)),
            ..Self::default()
        };
        for (index, role) in [Escort, Cleanup, Boost, Heal].into_iter().enumerate() {
            if allow & (2 << index) == 0 {
                continue;
            }
            let mut candidates = slots.iter().filter(|s| {
                let expected = c.x + (index + 1) * pitch;
                let position = if index <= 1 {
                    s.x.abs_diff(expected) <= pitch / 5 + 2
                } else {
                    s.x > c.x + 4 * pitch
                };
                position && kind(px, **s, role)
            });
            if let Some(slot) = candidates.next() {
                if candidates.next().is_none() {
                    deck.extra[index] = Some(Slot::bind(px, *slot));
                }
            }
        }
        if let (Some(b), Some(h)) = (deck.extra[2], deck.extra[3]) {
            if h.origin.x <= b.origin.x
                || h.origin.x.abs_diff(b.origin.x).abs_diff(pitch) > pitch / 5 + 1
            {
                deck.extra[2] = None;
                deck.extra[3] = None;
            }
        }
        deck.heroes = hero_strip(px, &r.rails, &deck, pitch);
        deck.bind_unique_keys(px, &slots);
        deck
    }
    // Include cards this plan never plays. An inferred slot between missing
    // rails may help identify a portrait but cannot grant keyboard input.
    fn bind_unique_keys(&mut self, px: &[u8], slots: &[Card]) {
        let mut labels = [0usize; 256];
        for &card in slots {
            let code = usize::from(legend(px, card));
            if code != 0 {
                labels[code] = if labels[code] == 0 { card.x } else { W };
            }
        }
        for slot in self
            .air
            .iter_mut()
            .chain(self.extra.iter_mut().flatten())
            .chain(self.heroes.iter_mut().flatten())
        {
            if labels[usize::from(slot.key)].abs_diff(slot.origin.x) > if self.wide { 2 } else { 0 }
            {
                slot.key = 0;
            }
        }
    }
    pub(super) fn confirm(mut self, previous: &Self) -> Self {
        if !self
            .air
            .zip(previous.air)
            .is_some_and(|(a, b)| a.agrees(&b))
        {
            return Self::default();
        }
        for (slot, old) in std::iter::once((&mut self.air, previous.air))
            .chain(self.extra.iter_mut().zip(previous.extra))
        {
            if let (Some(a), Some(b)) = (slot.as_mut(), old) {
                if a.key != b.key {
                    a.key = 0;
                }
            }
            if !slot.zip(old).is_some_and(|(a, b)| a.agrees(&b)) {
                *slot = None
            }
        }
        self.siege = self
            .siege
            .filter(|s| previous.siege.is_some_and(|p| s.agrees(&p)));
        if self.wide != previous.wide
            || (if self.wide {
                !self.wide_line()
            } else {
                self.flags() != 31
            })
            || !self
                .heroes
                .zip(previous.heroes)
                .is_some_and(|(current, old)| current.iter().zip(old).all(|(a, b)| a.agrees(&b)))
        {
            self.heroes = None;
        } else if let (Some(next), Some(old)) = (&mut self.heroes, &previous.heroes) {
            for (a, b) in next.iter_mut().zip(old) {
                a.header.confirm(b.header, a.origin, b.origin);
                if a.key != b.key {
                    a.key = 0;
                }
            }
        }
        self
    }
    pub(super) fn siege(&self, seq: u64, px: &[u8]) -> String {
        self.siege.map_or_else(
            || format!(r#"{{"seq":{seq},"card":false}}"#),
            |s| s.describe(seq, px, None),
        )
    }
    pub(super) fn lead_shortcut(&self, px: &[u8]) -> u8 {
        self.air.map_or(0, |s| s.shortcut(px))
    }
    pub(super) fn wide_line(&self) -> bool {
        self.wide && matches!(self.flags(), 7 | 15)
    }
    pub(super) fn has_heroes(&self) -> bool {
        self.heroes.is_some()
    }
    pub(super) fn flags(&self) -> u8 {
        if self.air.is_none() {
            return 0;
        }
        self.extra
            .iter()
            .enumerate()
            .fold(1, |v, (i, s)| v | if s.is_some() { 2 << i } else { 0 })
    }
    pub(super) fn measure(
        &self,
        seq: u64,
        step: u32,
        px: &[u8],
        finish: Option<[u16; 3]>,
    ) -> Option<String> {
        Some(
            self.extra
                .get((step - FIRST) as usize)?
                .as_ref()?
                .describe(seq, px, finish),
        )
    }
}

// Preserve the strongest bound entry. For an air column, take only shoulders
// on that same approach. Every candidate must be present in both scans.
pub(super) fn funnel(route: &mut Vec<Entry>, sites: &[strategy::Site], prior: &[strategy::Site]) {
    let count = route.iter().map(|e| e.units).sum::<u16>();
    if count < 6 {
        return;
    }
    let Some(lead) = route.first().map(|e| e.point) else {
        return;
    };
    let vector = |s: strategy::Site| (i64::from(s[2]) - 480, i64::from(s[3]) - 252);
    let (a, b) = vector(lead);
    let mut arms = [None; 2];
    let mut score = [i64::MIN; 2];
    for &s in sites {
        if !(195..=765).contains(&s[0])
            || !(58..=422).contains(&s[1])
            || s[4] < 95
            || s[5] < 15
            || !prior.iter().any(|q| super::adjacent(q, &s))
        {
            continue;
        }
        let (u, v) = vector(s);
        let side = a * v - b * u;
        let dot = a * u + b * v;
        let d = s[0].abs_diff(lead[0]) + s[1].abs_diff(lead[1]);
        if !(65..=197).contains(&d) || dot <= 0 || side.abs() * 2 > dot * 3 || side.abs() < 3500 {
            continue;
        }
        let slot = usize::from(side > 0);
        let value = i64::from(s[4] + s[5]) * 2 - i64::from(d.abs_diff(122));
        if value > score[slot] {
            score[slot] = value;
            arms[slot] = Some(s);
        }
    }
    let take = (count / 5).clamp(1, 3);
    let mut main = count;
    let mut next = vec![Entry {
        point: lead,
        units: count,
    }];
    for s in arms.into_iter().flatten() {
        if next
            .iter()
            .any(|e| e.point[0].abs_diff(s[0]) + e.point[1].abs_diff(s[1]) < 60)
        {
            continue;
        }
        main -= take;
        next.push(Entry {
            point: s,
            units: take,
        });
    }
    if next.len() > 1 {
        next[0].units = main;
        *route = next;
    }
}

// The boundary already samples the outside left/right ends every four
// rows. In this normalized isometric view, neighbours one tile apart
// change either 3*x+4*y or 3*x-4*y by the same pitch. Fit those two
// families separately. An isolated long wall cannot tell us the zoom.
fn lattice(rim: &[[u16; 3]]) -> Option<u16> {
    let mut families = [Vec::<i32>::new(), Vec::new()];
    for side in [1, 2] {
        let mut last = None;
        for pair in rim.windows(2) {
            let [[y0, ..], [y1, ..]] = [pair[0], pair[1]];
            let a = i32::from(pair[0][side]);
            let b = i32::from(pair[1][side]);
            if y1.checked_sub(y0) != Some(4) || !(4..=7).contains(&a.abs_diff(b)) {
                last = None;
                continue;
            }
            let axis = usize::from(a < b);
            let d = if axis == 0 { 4 } else { -4 };
            let line = (3 * (a + b) + d * i32::from(y0 + y1)) / 2;
            if last == Some(axis) {
                families[axis].push(line);
            }
            last = Some(axis);
        }
    }
    // Merge contiguous samples before voting so one long side cannot
    // outvote a set of shorter parallel segments. Require adjacent grid
    // intervals to disambiguate a half-pitch harmonic.
    let mut pairs = Vec::new();
    for family in &mut families {
        family.sort_unstable();
        let mut lines = Vec::new();
        let mut rest = &family[..];
        while let Some(&v) = rest.first() {
            let n = rest.partition_point(|&z| z - v <= 12);
            lines.push(rest[n / 2]);
            rest = &rest[n..];
        }
        if lines.len() < 4 {
            return None;
        }
        pairs.push(lines);
    }
    let score = |pitch: i32| {
        let mut value = 0;
        let mut neighbours = 0;
        for lines in &pairs {
            let mut hits = 0;
            let mut total = 0;
            for (i, a) in lines.iter().enumerate() {
                for b in &lines[..i] {
                    let distance = 4 * (a - b);
                    let count = (distance + pitch / 2) / pitch;
                    if !(1..=34).contains(&count) {
                        continue;
                    }
                    total += 1;
                    let miss = (count * pitch - distance).abs();
                    if miss <= 30 {
                        hits += 1;
                        value += 60 - miss;
                        neighbours += i32::from(count == 1);
                    }
                }
            }
            if hits < 4 || hits * 2 < total {
                return 0;
            }
        }
        if neighbours >= 2 {
            value
        } else {
            0
        }
    };
    let scores: Vec<_> = (120..=440).map(|p| (p, score(p))).collect();
    let &(p, best) = scores.iter().max_by_key(|e| e.1)?;
    if best == 0
        || scores
            .iter()
            .any(|&(v, s)| (v - p).abs() > 8 && s * 10 >= best * 9)
    {
        return None;
    }
    // Quarter-pixel projected pitch = 4 * 6 * horizontal tile step.
    // The projected disk has semi-axes 5*sqrt(2)*step and 3/4 of that.
    Some((f64::from(p) * 5.0 * std::f64::consts::SQRT_2 / 24.0).round() as u16)
}

pub(super) fn reach(rim: &[[u16; 3]], previous: &mut Option<u16>) -> u16 {
    let latest = lattice(rim);
    let known = previous.zip(latest);
    *previous = latest;
    match known {
        Some((a, b)) if a.abs_diff(b) <= 2 => (a + b) / 2,
        _ => 0,
    }
}

#[test]
fn two_orientations_and_surveys_must_agree_on_range() {
    // At this zoom one tile adds (8,6) pixels. Each pair of 12-row
    // sloping edges contributes one line to each orientation.
    let fixture = |pitch: i32| {
        let mut rows = Vec::new();
        for n in 0..6 {
            for y in (0..=12).step_by(4) {
                let r = 80 + 20 * n + y;
                let x = (n * pitch + 4 * r + 1) / 3;
                rows.push([r as u16, (120 + x) as u16, (840 - x) as u16]);
            }
        }
        rows
    };
    let mut last = None;
    let a = fixture(48);
    assert_eq!(reach(&a, &mut last), 0);
    assert_eq!(reach(&a, &mut last), 57);
    assert_eq!(reach(&fixture(72), &mut last), 0);
    assert_eq!(reach(&[], &mut last), 0);
    assert_eq!(reach(&a[..8], &mut last), 0);
}

// Read activity in overlapping bands from the outside wall toward the core. A
// flash must survive more than one pair of frames. Movement is not an
// identity, a damage attribution or a prediction of the final score.
const K: usize = 17 * 15;
struct Band {
    center: [u16; 2],
    spot: [u16; 2],
    last: [super::Pixel; K],
    baseline: [super::Pixel; K],
    signal: [u16; 4],
}
impl Band {
    fn patch(px: &[u8], center: [u16; 2]) -> [super::Pixel; K] {
        std::array::from_fn(|i| {
            pixel(
                px,
                usize::from(center[0]) + 4 * (i % 17) - 32,
                usize::from(center[1]) + 4 * (i / 17) - 28,
            )
        })
    }
    fn new(px: &[u8], p: &strategy::Site, t: u16, side: i32) -> Self {
        let at = |x: u16, to: u16| {
            ((u32::from(x) * (100 - u32::from(t)) + u32::from(to) * u32::from(t)) / 100) as u16
        };
        // Adjacent bands cover groups spreading along either side of a wall.
        // Their offsets are perpendicular in the projected ground plane.
        let dx = 3 * (480 - i32::from(p[2]));
        let dy = 4 * (252 - i32::from(p[3]));
        let scale = dx.abs().max(dy.abs()).max(1);
        let center = [
            (i32::from(at(p[2], 480)) - side * 40 * dy / scale).clamp(212, 748) as u16,
            (i32::from(at(p[3], 252)) + side * 30 * dx / scale).clamp(78, 400) as u16,
        ];
        Self::at(px, center)
    }
    fn at(px: &[u8], center: [u16; 2]) -> Self {
        let last = Self::patch(px, center);
        Self {
            center,
            spot: center,
            last,
            baseline: last,
            signal: [0; 4],
        }
    }
    fn sample(&mut self, px: &[u8], reset: bool) -> u16 {
        let cur = Self::patch(px, self.center);
        if reset {
            self.signal.fill(0);
            self.last = cur;
            return 0;
        }
        let mut energy = 0u16;
        let (mut sx, mut sy) = (0u16, 0u16);
        for (i, p) in cur.iter().enumerate() {
            if super::difference(self.last[i], *p) > 104
                && super::difference(self.baseline[i], *p) > 116
            {
                energy += 1;
                sx += 4 * (i as u16 % 17);
                sy += 4 * (i as u16 / 17);
            }
        }
        if energy > 0 {
            self.spot = [
                self.center[0] - 32 + sx / energy,
                self.center[1] - 28 + sy / energy,
            ];
        }
        self.last = cur;
        self.signal.rotate_left(1);
        self.signal[3] = energy;
        let mut levels = self.signal;
        levels.sort_unstable();
        if energy < 8 {
            0
        } else {
            // A fading flash must not inherit the peak from its previous frames.
            levels[1].min(energy)
        }
    }
}

// The outside pad can be 36 to 49 pixels from the red line. The strip
// centered on the line mixes activity inside the village with incoming
// movement, yet can miss the pad itself. Sample the full path separately.
struct Landing {
    band: Band,
    inward: [i32; 2],
    recent: [u16; 2],
    previous_inside: i32,
}

impl Landing {
    fn new(px: &[u8], p: &strategy::Site) -> Self {
        let dx = i32::from(p[2]) - i32::from(p[0]);
        let dy = i32::from(p[3]) - i32::from(p[1]);
        let inward = match (dx, dy) {
            (x, 0) if (36..=49).contains(&x.abs()) => [x.signum(), 0],
            (0, y) if (36..=49).contains(&y.abs()) => [0, y.signum()],
            _ => [0, 0],
        };
        // At 24 pixels outside the boundary, even the shorter half-axis
        // covers the farthest pad and extends four pixels past the line.
        let center = [
            (i32::from(p[2]) - 24 * inward[0]).clamp(164, 796) as u16,
            (i32::from(p[3]) - 24 * inward[1]).clamp(48, 420) as u16,
        ];
        Self {
            band: Band::at(px, center),
            inward,
            recent: [0; 2],
            previous_inside: 0,
        }
    }

    fn observe(&mut self, px: &[u8], edge: &Band, reset: bool) {
        if reset {
            self.previous_inside = 0;
            self.recent.fill(0);
        }
        self.band.sample(px, reset);
        let pad = self.band.signal[3];
        let raw = edge.signal[3];
        let [dx, dy] = self.inward;
        // Only discount motion on the inside of a measured line. A
        // straddling burst, retreat, busy landing or unclear axis still vetoes.
        let inside = (i32::from(edge.spot[0]) - i32::from(edge.center[0])) * dx
            + (i32::from(edge.spot[1]) - i32::from(edge.center[1])) * dy;
        let receding = inside + 4 < self.previous_inside;
        self.previous_inside = if raw >= 12 { inside } else { 0 };
        let pressure = if raw >= 12 && inside >= 12 && !receding && pad < 6 {
            6
        } else {
            raw.max(pad)
        };
        self.recent = [self.recent[1], pressure];
    }

    fn exposure(&self) -> u16 {
        self.recent[0].max(self.recent[1])
    }
}

#[derive(Clone, Copy, Default)]
struct Front {
    lane: u16,
    level: u16,
    center: [u16; 2],
}

// Keep a moving cluster when another part of the same approach flickers.
// The previous observation breaks near ties, never supplies missing motion.
fn follow(last: Option<Front>, options: impl Iterator<Item = Front>) -> Option<Front> {
    options.filter(|f| f.level >= 12).max_by_key(|f| {
        let near = last.is_some_and(|p| {
            p.lane == f.lane
                && p.center[0].abs_diff(f.center[0]) + p.center[1].abs_diff(f.center[1]) <= 48
        });
        (u32::from(f.level) * if near { 5 } else { 4 }, f.level)
    })
}

const STRIP: [(u16, i32); 11] = [
    (12, 0),
    (34, 0),
    (56, 0),
    (74, 0),
    (0, 0),
    (12, -1),
    (12, 1),
    (34, -1),
    (34, 1),
    (56, -1),
    (56, 1),
];

pub(super) struct Advance {
    pub(super) line: bool,
    bands: Vec<[Band; STRIP.len()]>,
    landings: [[u16; 2]; 3],
    paths: Vec<Landing>,
    active: [Option<Front>; 3],
    cover: [Option<(usize, u16)>; 3],
    pub(super) screened: u16,
    tracks: [cast::Track; 3],
    casts: [[u16; 6]; 3],
    bars: [ability::Guard; 4],
    lit: [Option<ability::LitPortrait>; 4],
    selected: [(u64, u8); 4],
    healing: u16,
    radius: u16,
    last: u64,
}
impl Advance {
    pub(super) fn new(px: &[u8], entries: &[Entry], radius: u16) -> Self {
        Self {
            radius,
            line: false,
            bands: entries
                .iter()
                .take(3)
                .map(|e| STRIP.map(|(t, side)| Band::new(px, &e.point, t, side)))
                .collect(),
            paths: entries
                .iter()
                .take(3)
                .map(|e| Landing::new(px, &e.point))
                .collect(),
            landings: std::array::from_fn(|i| {
                entries.get(i).map_or([0; 2], |e| [e.point[0], e.point[1]])
            }),
            active: [None; 3],
            cover: [None; 3],
            screened: 0,
            tracks: [cast::Track::default(); 3],
            casts: [[0; 6]; 3],
            bars: std::array::from_fn(|_| ability::Guard::default()),
            lit: [None; 4],
            selected: [(0, 0); 4],
            healing: 0,
            last: 0,
        }
    }
    pub(super) fn lanes(&self) -> [[u16; 6]; 3] {
        self.casts
    }
    pub(super) fn healing(&self) -> u16 {
        self.healing
    }

    // Choose a secondary approach among the entries that passed both
    // boundary scans. Prefer room to spread and less competing motion.
    // Return a lane number only. Ground points remain in the sealed plan.
    pub(super) fn alternate(&self, lane: u16) -> usize {
        let Some(i) = lane.checked_sub(1).map(usize::from) else {
            return 0;
        };
        let Some(band) = self.bands.get(i) else {
            return 0;
        };
        let [x, y] = band[4].center;
        self.bands
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != i)
            .max_by_key(|(k, b)| {
                let [u, v] = b[4].center;
                let distance = 3 * u32::from(x.abs_diff(u)) + 4 * u32::from(y.abs_diff(v));
                let busy = self.active[*k].map_or(0, |f| u32::from(f.level));
                distance * 100 / (32 + busy)
            })
            .map_or(0, |(k, _)| k + 1)
    }

    // Return the observed lane, activity and two bounded support points.
    // Stationary or stale evidence cannot generate a target.
    pub(super) fn observe(&mut self, px: &[u8], stamp: u64) -> [u16; 6] {
        let reset = stamp <= self.last || stamp - self.last > 4_500_000;
        self.last = stamp;
        let mut best = (0, false);
        let mut screened = 0;
        for (lane, bands) in self.bands.iter_mut().enumerate() {
            let previous = if reset { None } else { self.active[lane] };
            let mut levels = [0; STRIP.len()];
            self.active[lane] = follow(
                previous,
                bands.iter_mut().enumerate().map(|(k, band)| {
                    levels[k] = band.sample(px, reset);
                    Front {
                        lane: lane as u16 + 1,
                        level: levels[k],
                        center: band.center,
                    }
                }),
            );
            let prior = if reset { None } else { self.cover[lane] };
            let path = &mut self.paths[lane];
            path.observe(px, &bands[4], reset);
            let edge = path.exposure();
            self.cover[lane] = vanguard::screen(&levels, edge, self.radius != 0, prior);
            // Spell coverage can alternate between clusters. A hero needs
            // the same sheltered approach across observations instead.
            if let Some(strength) =
                vanguard::backing(prior, self.cover[lane], edge, self.radius != 0)
            {
                let key = (strength, self.screened == lane as u16 + 1);
                if key > best {
                    best = key;
                    screened = lane as u16 + 1;
                }
            }
            let spot = self.active[lane]
                .and_then(|f| bands.iter().find(|b| b.center == f.center).map(|b| b.spot));
            self.tracks[lane].observe(spot, stamp);
        }
        self.screened = screened;
        let (casts, [boost, heal]) = cast::targets(&self.active, &self.tracks, self.radius);
        self.casts = casts;
        self.healing = heal;
        if boost == 0 {
            [0; 6]
        } else {
            casts[usize::from(boost) - 1]
        }
    }
}

// A small two-choice comparison for the same lead inventory and observed
// formation. The owner sends only completed numeric observations from this
// exact controller. No field coordinates or outcomes for unplayed choices.
pub(super) fn timing(rows: &str, deck: u8, stock: u16, groups: usize) -> [u32; 3] {
    if deck & 15 != 15 || rows.is_empty() || rows.len() > 2048 || !rows.is_ascii() {
        return [0; 3];
    }
    let mut count = [0u32; 2];
    let mut sum = [0u32; 2];
    for (n, item) in rows.split(';').enumerate() {
        if n >= 96 {
            return [0; 3];
        }
        let mut values = item.split(',');
        let mut read = || {
            values.next().and_then(|v| {
                if v.is_empty() || v.len() > 3 || !v.bytes().all(|i| i.is_ascii_digit()) {
                    None
                } else {
                    v.parse::<u32>().ok()
                }
            })
        };
        let (Some(mask), Some(lead), Some(lanes), Some(variant), Some(score)) =
            (read(), read(), read(), read(), read())
        else {
            return [0; 3];
        };
        if values.next().is_some()
            || !matches!(mask, 15 | 31)
            || !(8..=60).contains(&lead)
            || !(1..=3).contains(&lanes)
            || variant > 1
            || score > 100
        {
            return [0; 3];
        }
        if mask != u32::from(deck) || lead != u32::from(stock) || lanes as usize != groups {
            continue;
        }
        count[variant as usize] += 1;
        sum[variant as usize] += score;
    }
    // Balance early observations. A modest difference on unrelated maps
    // should not lock in a single timing after one high score.
    let [a, b] = count;
    let fallback = u32::from(a > b);
    let pick = if a.min(b) < 3 {
        fallback
    } else {
        let gap = i64::from(sum[1] * a) - i64::from(sum[0] * b);
        if gap.abs() < i64::from(6 * a * b) {
            fallback
        } else {
            u32::from(gap > 0)
        }
    };
    [pick, a, b]
}

#[test]
fn compare_only_completed_matching_timings() {
    let choose = |s: &str| timing(s, 31, 17, 2);
    assert_eq!(choose(""), [0, 0, 0]);
    assert_eq!(choose("31,17,1,0,90;15,17,2,0,70;31,16,2,0,70"), [0, 0, 0]);
    assert_eq!(choose("31,17,2,0,37"), [1, 1, 0]);
    assert_eq!(choose("31,17,2,0,37;31,17,2,1,102"), [0, 0, 0]);
    let right = "31,17,2,0,10;31,17,2,1,45;31,17,2,0,40;31,17,2,1,60;31,17,2,0,25;31,17,2,1,79";
    assert_eq!(choose(right), [1, 3, 3]);
    assert_eq!(
        choose(
            &right
                .replace(",1,", ",0,")
                .replace(",0,10", ",1,10")
                .replace(",0,40", ",1,40")
                .replace(",0,25", ",1,25")
        ),
        [0, 3, 3]
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concentrate_only_on_bound_shoulders() {
        let a = [480, 80, 480, 120, 99, 19];
        let l = [377, 81, 377, 122, 98, 19];
        let r = [577, 76, 577, 117, 99, 19];
        let far = [490, 400, 490, 360, 98, 19];
        let mut route = vec![
            Entry { point: a, units: 9 },
            Entry {
                point: far,
                units: 4,
            },
        ];
        funnel(&mut route, &[a, l, r, far], &[a, l, far]);
        assert_eq!(route.len(), 2);
        assert_eq!(route[0].units, 11);
        assert_eq!(route[1].point, l);
        assert_eq!(route[1].units, 2);
        funnel(&mut route, &[a, l, r, far], &[a, l, r, far]);
        assert_eq!(route.len(), 3);
        assert_eq!(route.iter().map(|e| e.units).sum::<u16>(), 13);
        assert_eq!(route[0].point, a);
    }
    #[test]
    fn support_requires_sustained_local_changes() {
        let mut px = vec![0; super::super::BYTES];
        let mut a = Advance::new(
            &px,
            &[Entry {
                point: [530, 91, 530, 134, 96, 17],
                units: 9,
            }],
            64,
        );
        let [cx, cy] = a.bands[0][1].center.map(usize::from);
        let paint = |px: &mut [u8], v: u8| {
            for y in cy - 14..=cy + 14 {
                for x in cx - 16..cx + 16 {
                    px[4 * (y * W + x)..4 * (y * W + x) + 3].fill(v);
                }
            }
        };
        paint(&mut px, 245);
        assert_eq!(a.observe(&px, 200_000), [0; 6]);
        for i in 2..6 {
            assert_eq!(a.observe(&px, i * 200_000), [0; 6]);
        }
        for (i, v) in [95, 235, 88, 213].into_iter().enumerate() {
            paint(&mut px, v);
            let out = a.observe(&px, 2_000_000 + i as u64 * 200_000);
            if i >= 2 {
                assert_eq!(out[0], 1);
                assert!(out[1] > 15);
                // A flickering but stationary cluster offers no heading.
                assert_eq!(&out[2..4], &out[4..6]);
                assert!(out[2].abs_diff(cx as u16) <= 3 && out[3].abs_diff(cy as u16) <= 3);
            }
        }
        assert_eq!(a.observe(&px, 20_000_000), [0; 6]);
    }
    #[test]
    fn near_ties_cannot_replay_an_inactive_front() {
        let a = Front {
            lane: 1,
            level: 31,
            center: [312, 240],
        };
        let b = Front {
            center: [450, 215],
            level: 38,
            ..a
        };
        let pick = |x, y| follow(Some(a), [x, y].into_iter()).map(|f| f.center);
        assert_eq!(pick(a, b), Some(a.center));
        assert_eq!(pick(a, Front { level: 60, ..b }), Some(b.center));
        assert_eq!(pick(Front { level: 0, ..a }, b), Some(b.center));
        assert_eq!(pick(Front::default(), Front::default()), None);
    }

    #[test]
    fn one_missing_interior_rail_requires_two_bounded_cells() {
        let c = cell(215, 44);
        let b = cell(479, 44);
        let rails = [237, 281, 325, 369, 413, 457];
        let centers = |r: &[u16]| hero_cells(r, c, b, 44).map(|cards| cards.map(|a| a.x));
        let expected = Some([303, 347, 391, 435]);
        assert_eq!(centers(&rails), expected);
        // Same four portraits, one obscured inside rail, two different
        // estimates from the full army bar. The header must not shift.
        for pitch in [44, 46] {
            let cards = hero_cells(
                &[293, 345, 436, 479, 525],
                cell(269, pitch),
                cell(549, pitch),
                pitch,
            )
            .unwrap();
            assert_eq!(
                cards.map(|c| (c.x, c.width)),
                [(367, 40), (413, 40), (457, 40), (502, 40)]
            );
        }
        for i in 0..rails.len() {
            let mut shortened = rails.to_vec();
            shortened.remove(i);
            assert_eq!(
                centers(&shortened),
                (2..=4).contains(&i).then_some(expected.unwrap())
            );
        }
        assert_eq!(centers(&[237, 281, 369, 457]), None);
        assert_eq!(centers(&[237, 281, 339, 413, 457]), None);
        assert_eq!(centers(&[237, 281, 341, 345, 413, 457]), None);
        assert_eq!(centers(&[237, 281, 325, 368, 369, 413, 457]), None);
    }

    #[test]
    fn follow_the_flank_only_while_it_moves() {
        let mut px = vec![0; super::super::BYTES];
        let mut a = Advance::new(
            &px,
            &[
                Entry {
                    point: [210, 220, 260, 252, 98, 19],
                    units: 10,
                },
                Entry {
                    point: [705, 280, 632, 279, 98, 19],
                    units: 5,
                },
            ],
            0,
        );
        assert_eq!(a.alternate(0), 0);
        assert_eq!(a.alternate(3), 0);
        let [cx, cy] = a.bands[0][8].center.map(usize::from);
        for (i, v) in [240, 40, 220, 90].into_iter().enumerate() {
            for y in cy + 6..cy + 18 {
                for x in cx - 15..=cx + 15 {
                    let k = 4 * (y * W + x);
                    px[k..k + 3].fill(v);
                }
            }
            a.observe(&px, 1_000_000 + i as u64 * 750_000);
        }
        assert_eq!(a.lanes()[0][0], 1);
        assert_eq!(a.lanes()[1], [0; 6]);
        assert_eq!(a.alternate(1), 2);
        assert_eq!(a.observe(&px, 9_000_000), [0; 6]);
        assert_eq!(a.lanes(), [[0; 6]; 3]);
    }

    #[test]
    fn health_needs_an_independent_horizontal_transition() {
        let mut px = vec![0; super::super::BYTES];
        let c = cell(375, 44);
        for y in [521, 522, 483, 484] {
            for x in 361..389 {
                px[4 * (y * W + x) + 1] = 211;
            }
            assert_eq!(health_strip(&px, c), y == 484);
        }
    }

    #[test]
    fn four_troops_bind_independently_of_the_spell_strip() {
        use super::super::{thumb, Source, Survey, H};

        let mut px = vec![0; super::super::BYTES];
        // Synthetic colour bands, no game images or stored portraits.
        for (i, colours) in [
            [[225, 60, 30], [223, 40, 190], [68, 68, 68]],
            [[216, 50, 20], [30, 190, 220], [70, 70, 70]],
            [[30, 40, 220], [35, 40, 226], [64, 64, 64]],
            [[240, 240, 240], [10, 30, 221], [226, 40, 30]],
        ]
        .iter()
        .enumerate()
        {
            for y in 160..223 {
                for j in 0..63 {
                    let first = if i == 0 { 34 } else { 20 };
                    let [r, g, b] = colours[if j < first {
                        0
                    } else if j < 40 {
                        1
                    } else {
                        2
                    }];
                    let p = 4 * (y * W + 426 + i * 69 + j);
                    px[p..p + 3].copy_from_slice(&[b, g, r]);
                }
            }
        }
        assert!(wide_roster(&px));
        px[282 * W * 4..336 * W * 4].fill(240);
        // The controller needs the mixed reply and the third troop as its field reference.
        let source = Source {
            w: W,
            h: H,
            epoch: 1,
            seq: 1,
            stamp: 1,
            age: 0,
        };
        let mut survey = Survey::default();
        assert_eq!(
            survey.sample(0, source, 8, &px).as_deref(),
            Some(r#"{"seq":1,"stock":8,"mixed":true}"#)
        );
        assert_eq!(survey.original, Some(thumb(&px, 564, 160, 63, 64)));
        assert!(Survey::default().sample(0, source, 7, &px).is_none());
        for y in 160..223 {
            px[4 * (y * W + 633)..4 * (y * W + 696)].fill(0);
        }
        assert!(!wide_roster(&px));
    }

    #[test]
    fn unrelated_cards_do_not_form_a_deck() {
        let px = vec![80; super::super::BYTES];
        assert_eq!(roster(&px), 0);
        assert_eq!(Deck::default().flags(), 0);
    }
}
