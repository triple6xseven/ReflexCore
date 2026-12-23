//! Observations only. The private owner decides whether to act on this frame.
use super::{
    distance, field_portrait, health_strip, hero_face, locate, palette, pixel, selection, Advance,
    Card, Deck, Slot, Thumb, STRIP,
};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stance {
    Unclear,
    Ready,
    Selected,
    Health,
    DimWithHealth,
}

// The red and white portrait has a red patch in its upper right. Use the
// spatial pattern as well as the palette. The card number is not an identity.
fn crest(face: &Thumb) -> bool {
    let contrast = |start: usize| {
        (0..4)
            .flat_map(|y| &face[8 * y + start..8 * y + start + 4])
            .map(|&[b, g, r]| i32::from(r) - i32::from(g.max(b)))
            .sum::<i32>()
    };
    let red = contrast(4);
    red >= 640 && red >= contrast(0) + 360
}

fn dimmed(old: &Thumb, now: &Thumb) -> bool {
    // Require preserved portrait relief and a local loss of color. A dim
    // ability is unavailable. Its cause and its effect are still unknown.
    let gray = |&[b, g, r]: &[u8; 3]| (u32::from(b) + 2 * u32::from(g) + u32::from(r)) / 4;
    let mut muted = 0;
    let mut error = 0;
    let mut low = 255;
    let mut high = 0;
    for (a, b) in old.iter().zip(now) {
        let span = |c: &[u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
        muted += u32::from(span(a) > 48 && span(b) < 22);
        low = low.min(gray(b));
        high = high.max(gray(b));
        error += gray(a).abs_diff(gray(b));
    }
    muted >= 16 && high - low > 85 && error < 64 * 40
}

// Only a temporarily lost neighbor with an otherwise ready card can wait.
// A colored health fragment or a change of identity is a hard veto.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Neighbor = 1,
    Portrait,
    ShortHealth,
    Outline,
    Ambiguous,
}

// Card numbers are indices in the four verified portraits, never hotkeys.
// An earlier order may have an unreadable bar. The owner tracks each separately.
const CREST: usize = 1;

impl Advance {
    fn order(&self) -> [usize; 4] {
        // The support portrait follows the entire line first. Changing
        // the order cannot move the crest or grant a different power.
        if self.line {
            [3, 1, 0, 2]
        } else {
            [1, 0, 3, 2]
        }
    }
}

// The wide bar leaves the battlefield visible above the cards. A pale
// tile there can light multiple shortcuts at once. Only the raised rim
// of the original slot can signal selection, even if the portrait moved.
fn hero_stroke(px: &[u8], origin: Card, sample: Card) -> usize {
    if !(54..=60).contains(&origin.width) {
        return selection(px, sample);
    }
    let top = origin.bottom.saturating_sub(origin.width * 5 / 4);
    super::super::selection_band(px, sample, top.saturating_sub(7), top + 1)
}

fn portrait(px: &[u8], slot: &Slot, hero: usize, health: bool) -> Result<(Stance, Card), Hold> {
    let c = slot.origin;
    let face = field_portrait(px, c);
    let result = if health && dimmed(&slot.face, &face) {
        (Stance::DimWithHealth, c)
    } else {
        if !health && partial_strip(px, c, slot.header) {
            return Err(Hold::ShortHealth);
        }
        let colors = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
        if !hero_face(hero, colors) {
            return Err(Hold::Portrait);
        }
        let live = locate(px, &slot.face, c.width, Some(c));
        if !live.valid()
            || live.x.abs_diff(c.x) > 5
            || live.error >= 95
            || !same_face(px, slot, &face, live.x, hero == CREST)
        {
            return Err(Hold::Portrait);
        }
        let stroke = hero_stroke(px, c, c).max(hero_stroke(px, c, live));
        let state = if health {
            Stance::Health
        } else if stroke < 65 {
            Stance::Ready
        } else if stroke >= 74 {
            Stance::Selected
        } else {
            return Err(Hold::Outline);
        };
        // Track the original HUD bounds after deployment. A portrait highlight
        // can shift the best visual match by several pixels.
        (state, if health { c } else { live })
    };
    Ok(result)
}

fn read(
    px: &[u8],
    group: &[Slot; 4],
    rank: usize,
    order: [usize; 4],
) -> Result<(Stance, Card, u8), Hold> {
    let hero = *order.get(rank).ok_or(Hold::Ambiguous)?;
    if group
        .iter()
        .enumerate()
        .any(|(i, s)| crest(&s.face) != (i == CREST))
    {
        return Err(Hold::Ambiguous);
    }
    let slot = &group[hero];
    let result = portrait(px, slot, hero, health_strip(px, slot.origin))?;
    for (index, neighbor) in group.iter().enumerate() {
        if index == hero {
            continue;
        }
        // A spent slot's animation or fading bar says nothing about the
        // next bound portrait. Only its own health can authorize a power.
        // Still reject an unexpected deployment further down the order.
        if order[..rank].contains(&index) {
            continue;
        }
        let c = neighbor.origin;
        let deployed = health_strip(px, c);
        if rank > 0 && deployed {
            return Err(Hold::Ambiguous);
        }
        let face = field_portrait(px, c);
        let colors = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
        if rank == 0 && deployed && dimmed(&neighbor.face, &face) {
            continue;
        }
        if !hero_face(index, colors)
            || distance(&neighbor.face, &face) >= 85
            || crest(&face) != (index == CREST)
        {
            return Err(if result.0 == Stance::Ready {
                Hold::Neighbor
            } else {
                Hold::Ambiguous
            });
        }
    }
    let key = if result.0 == Stance::Ready {
        slot.shortcut(px)
    } else {
        0
    };
    Ok((result.0, result.1, key))
}

// Re-sample the original card at the offset that best preserves its
// interior. The measured frame bounds the search. Never pick an offset
// because it happens to contain more red pixels.
fn same_face(px: &[u8], slot: &Slot, face: &Thumb, found: usize, lead: bool) -> bool {
    if crest(face) == lead && distance(&slot.face, face) < 85 {
        return true;
    }
    let c = slot.origin;
    let top = c.bottom - c.width * 5 / 4;
    let Some(rim) = raised_rim(px, c, slot.header.start(px, c), top, slot.header.divider) else {
        return false;
    };
    // Match the bound interior over the measured vertical travel. A
    // shifted portrait can sample either side of the nearest scaled pixel.
    if found.abs_diff(c.x) > 3 {
        return false;
    }
    // Wide selections grow around the same center, while the compact
    // frame moves up. Score both against the same original portrait.
    let rise = top - rim;
    let (width, first, last) = if (54..=60).contains(&c.width) {
        let bottom = c.bottom + rise / 2;
        (c.width + rise, bottom, bottom + 2)
    } else {
        (c.width, c.bottom - rise, c.bottom)
    };
    (c.x - 1..=c.x + 1)
        .flat_map(|x| {
            (first..=last.min(super::super::H - 1)).map(move |bottom| Card {
                x,
                bottom,
                width,
                ..c
            })
        })
        .map(|card| field_portrait(px, card))
        .min_by_key(|sample| distance(&slot.face, sample))
        .is_some_and(|best| distance(&slot.face, &best) < 59 && crest(&best) == lead)
}

// The HUD is fixed for this attempt, but the selected portrait rises inside
// it. Learn the painted header on the same bound card. A mask bit needs
// both original frame bindings. No image survives a run.
#[derive(Clone, Copy, Default)]
pub(super) struct Header {
    paint: [u64; 9],
    divider: usize,
}

fn ink(px: &[u8], x: usize, y: usize) -> i16 {
    let [b, g, r] = pixel(px, x, y);
    let vivid = g.max(r) > 130 && g.max(r).saturating_sub(b) > 64;
    if vivid && r.abs_diff(g) > 45 {
        i16::from(r) - i16::from(g)
    } else {
        0
    }
}

impl Header {
    pub(super) fn bind(px: &[u8], c: Card) -> Self {
        let divider = super::status_start(px, c);
        let top = c.bottom - c.width * 5 / 4;
        if divider == top.saturating_sub(9) {
            return Self::default();
        }
        let paint = std::array::from_fn(|dy| {
            let mut row = 0;
            for i in 0..c.width {
                if ink(px, c.x + i - c.width / 2, top + dy) > 0 {
                    row |= 1 << i;
                }
            }
            row
        });
        Self { paint, divider }
    }

    pub(super) fn confirm(&mut self, old: Self, c: Card, before: Card) {
        if self.divider != old.divider {
            *self = Self::default();
            return;
        }
        let left = |p: Card| p.x - p.width / 2;
        for (row, prior) in self.paint.iter_mut().zip(old.paint) {
            *row &= if left(c) >= left(before) {
                prior >> (left(c) - left(before))
            } else {
                prior << (left(before) - left(c))
            };
        }
    }

    // Only the two-dimensional red pattern of this card can move with it.
    // The top edge and one adjacent row must agree. Neither a green pixel
    // nor a horizontal streak outside the registered face can be discounted.
    fn painted(&self, px: &[u8], c: Card, x: usize, y: usize, rim: Option<usize>) -> bool {
        let top = c.bottom - c.width * 5 / 4;
        let edge = rim.unwrap_or(top);
        if y < edge || self.divider == 0 || (x - 4..=x).any(|u| ink(px, u, y) <= 0) {
            return false;
        }
        let run = 31u64 << (x - 4 + c.width / 2 - c.x);
        let offset = y - edge;
        let range = if rim.is_some() {
            offset.saturating_sub(1)..=offset + 1
        } else {
            offset..=offset
        };
        range.filter_map(|r| self.paint.get(r)).any(|&row| {
            let mut mask = row | (row << 1) | (row >> 1);
            if rim.is_some() && (54..=60).contains(&c.width) {
                mask |= (row << 2) | (row >> 2) | (row << 3) | (row >> 3);
            }
            mask & run == run
        }) && [y - 1, y + 1].into_iter().any(|v| {
            // A diagonal edge can touch at either end of this run.
            (x - 4..=x).any(|u| ink(px, u, v) > 0)
                && (x - 6..=x + 2).filter(|&u| ink(px, u, v) > 0).count() >= 3
        })
    }

    fn start(&self, px: &[u8], c: Card) -> usize {
        let start = super::status_start(px, c);
        // An animation can obscure a few samples of the continuous divider.
        // Require the original row and check the outside edges again.
        if self.divider != 0 && start == (c.bottom - c.width * 5 / 4).saturating_sub(9) {
            let top = c.bottom - c.width * 5 / 4;
            let mut rows = (start + 1..=top - 3).filter(|&y| {
                if (54..=60).contains(&c.width) {
                    super::hero_divider(px, y)
                } else {
                    super::divider_at(px, y, 28)
                }
            });
            if rows.next() == Some(self.divider) && rows.next().is_none() {
                return self.divider;
            }
        }
        start
    }
}

// Fit the selection frame to the live card, independently of its color.
// Both the top and the side must move together. A line in the terrain or
// a flash in a different slot cannot register this portrait.
fn raised_rim(px: &[u8], c: Card, first: usize, top: usize, registered: usize) -> Option<usize> {
    let wide = (54..=60).contains(&c.width);
    if !wide && !(32..=52).contains(&c.width) {
        return None;
    }
    let white = |x, y, limit| pixel(px, x, y).into_iter().all(|v| v > limit);
    let half = c.width / 3;
    let mut rows =
        (first + 1..=top).filter(|&y| (c.x - half..=c.x + half).all(|x| white(x, y, 198)));
    let mut rim = rows.next()?;
    // A scaled selection can have two adjacent bright rows. Only the
    // bottom of a single band bounds the moving artwork.
    if wide && rows.clone().next() == Some(rim + 1) {
        rim = rows.next()?;
    }
    if rows.next().is_some() || !(1..=7).contains(&(top - rim)) {
        return None;
    }
    let right = c.x + c.width / 2;
    let wall = |edge: usize, radius: usize, limit, required| {
        (edge - radius..=edge + radius)
            .any(|x| (rim + 3..=rim + 17).filter(|&y| white(x, y, limit)).count() >= required)
    };
    if wide {
        return (registered != 0
            && first == registered
            && wall(right, 5, 190, 12)
            && wall(c.x - c.width / 2, 5, 190, 12))
        .then_some(rim);
    }
    if first > top.saturating_sub(9) && wall(right, 3, 198, 12) {
        return Some(rim);
    }
    // Equipment icons can cover part of the divider. Keep the entire
    // exposed band under scrutiny. Only register the inside artwork if the
    // original divider, the bright top and both antialiased sides survive.
    if registered == 0
        || registered >= rim
        || selection(px, c) < 90
        || !wall(right, 4, 170, 14)
        || !wall(c.x - c.width / 2, 4, 170, 7)
    {
        return None;
    }
    let mut borders = (top - 8..=top - 3).filter(|&y| super::divider_at(px, y, 23));
    (borders.next() == Some(registered) && borders.next().is_none()).then_some(rim)
}

// Status ink outside the frame is never painted artwork. Inside the frame
// reject new ink, green fragments and isolated single-row streaks. Align the
// existing two-row pattern with a one-pixel tolerance for rasterization.
fn partial_strip(px: &[u8], c: Card, header: Header) -> bool {
    let top = c.bottom - c.width * 5 / 4;
    let first = header.start(px, c);
    let half = c.width * 3 / 8;
    let rim = raised_rim(px, c, first, top, header.divider);
    (first..=top + 2).any(|y| {
        let mut run = 0;
        (c.x - half..=c.x + half).any(|x| {
            run = if ink(px, x, y) != 0 { run + 1 } else { 0 };
            if run < 5 {
                return false;
            }
            if header.painted(px, c, x, y, rim) {
                return false;
            }
            if y != first || first <= top.saturating_sub(9) || x - 4 <= c.x {
                return true;
            }
            !(x - 4..=x).all(|u| {
                ink(px, u, y) > 0
                    && (ink(px, u, y - 2) > 0 || ink(px, u, y - 3) > 0)
                    && ink(px, u, y + 1) == 0
            })
        })
    })
}

#[repr(u16)]
#[derive(Debug, PartialEq, Eq)]
enum Advice {
    NoFront,
    Exposed,
    Weak,
    TooFar,
    Follow,
}

// Compare measured activity ahead with activity at the boundary. The latter
// is an exposure proxy, not a count of defenders or their attack radius.
// Unknown equipment adds a margin. Unknown scale increases it further.
fn compare(depth: u16, motion: u16, edge: u16, scale: bool) -> Advice {
    if edge >= 12 {
        Advice::Exposed
    } else if depth == 0 || motion < 12 {
        Advice::NoFront
    } else if depth > 56 {
        Advice::TooFar
    } else if motion < edge + if scale { 16 } else { 24 } {
        Advice::Weak
    } else {
        Advice::Follow
    }
}

// A lane can have an advancing tip and a following band of activity.
// Use only the latter for entry, never a remembered location without a
// new measurement. The owner still verifies the entry after selection.
pub(super) fn screen(
    levels: &[u16; STRIP.len()],
    edge: u16,
    measured: bool,
    previous: Option<(usize, u16)>,
) -> Option<(usize, u16)> {
    let viable = |k: usize| {
        let t = STRIP[k].0;
        matches!(t, 34 | 56) && compare(t, levels[k], edge, measured) == Advice::Follow
    };
    let k = previous.map(|p| p.0).filter(|&k| viable(k)).or_else(|| {
        (0..STRIP.len())
            .filter(|&k| viable(k))
            .max_by_key(|&k| (levels[k], STRIP[k].1 == 0, STRIP[k].0))
    })?;
    Some((k, levels[k]))
}

// A spell can follow activity near the core. For a hero, rank only
// persistent middle bands, by the weaker of the two margins over the
// boundary. The owner still verifies cover before and after selection.
pub(super) fn backing(
    before: Option<(usize, u16)>,
    now: Option<(usize, u16)>,
    edge: u16,
    measured: bool,
) -> Option<u16> {
    let (a, old) = before?;
    let (b, new) = now?;
    let (depth, side) = STRIP[b];
    let level = old.min(new);
    if !matches!(STRIP[a].0, 34 | 56)
        || !matches!(depth, 34 | 56)
        || depth < STRIP[a].0
        || side != STRIP[a].1
        || compare(depth, level, edge, measured) != Advice::Follow
    {
        return None;
    }
    Some(level - edge)
}

impl Advance {
    // Preselection and placement need cover between the entry and the core.
    // Keep a still-supported band even when a brighter fight moves elsewhere.
    // Later observations report the actual leading group, including retreats.
    fn approaches(&self, behind: bool) -> Vec<Approach> {
        self.bands
            .iter()
            .enumerate()
            .map(|(i, bands)| {
                let edge = &bands[4];
                let front = self.active[i].and_then(|f| {
                    bands
                        .iter()
                        .position(|b| b.center == f.center)
                        .map(|k| (k, f.level))
                });
                let cover = if behind { self.cover[i] } else { None };
                let (depth, side, motion) = cover
                    .or(front)
                    .map(|(k, level)| (STRIP[k].0, (STRIP[k].1 + 1) as u16, level))
                    .unwrap_or((0, 1, 0));
                Approach {
                    lane: (i + 1) as u16,
                    landing: self.landings[i],
                    boundary: edge.center,
                    depth,
                    side,
                    motion,
                    exposure: if behind {
                        self.paths[i].exposure()
                    } else {
                        edge.signal[2].max(edge.signal[3])
                    },
                }
            })
            .collect()
    }

    fn corridors(&self, routes: &[Approach]) -> Vec<[u16; 3]> {
        routes
            .iter()
            .map(|p| {
                let advice = compare(p.depth, p.motion, p.exposure, self.radius != 0);
                [advice as u16, p.depth, p.side]
            })
            .collect()
    }
}

impl Deck {
    pub(in super::super) fn maintain_bars(&self, px: &[u8], advance: &mut Advance) {
        if !advance.line || !self.wide_line() {
            return;
        }
        let Some(group) = &self.heroes else { return };
        for (rank, hero) in advance.order().into_iter().enumerate() {
            let c = group[hero].origin;
            if advance.selected[rank].1 == 2 && hero_stroke(px, c, c) < 65 {
                advance.bars[rank].maintain(px, c, advance.last);
            }
        }
    }

    // One capture and four independent calibrations. Deployment order
    // controls admission, never the identity of an active portrait.
    fn health_rows(&self, px: &[u8], advance: &mut Advance, watching: bool) -> [[usize; 7]; 4] {
        std::array::from_fn(|rank| {
            let hero = advance.order()[rank];
            // An equipped hero changes face after landing. Bind its raised
            // strip to two previous selection frames on this exact slot.
            if let Some(group) = &self.heroes {
                let slot = &group[hero];
                let c = slot.origin;
                if advance.selected[rank].1 == 2 && hero_stroke(px, c, c) < 65 {
                    let face = field_portrait(px, c);
                    let dim = dimmed(&slot.face, &face);
                    if watching {
                        if let Some(old) = advance.lit[rank]
                            .as_ref()
                            .and_then(|lit| lit.reference(px, c, advance.last))
                        {
                            if dimmed(old, &face) {
                                advance.bars[rank] = Default::default();
                                return [
                                    hero + 1,
                                    Stance::DimWithHealth as usize,
                                    c.x,
                                    c.bottom - c.width / 2,
                                    0,
                                    0,
                                    0,
                                ];
                            }
                        }
                    }
                    if !dim {
                        if let Some([peak, now, risk]) =
                            advance.bars[rank].elevated(px, c, advance.last)
                        {
                            if let Some(lit) = advance.bars[rank].lit(face) {
                                advance.lit[rank] = Some(lit);
                            }
                            return [
                                hero + 1,
                                Stance::Health as usize,
                                c.x,
                                c.bottom - c.width / 2,
                                peak,
                                now,
                                risk,
                            ];
                        }
                    }
                }
            }
            let tracked = self.heroes.as_ref().and_then(|group| {
                let slot = &group[hero];
                // Only mode 23 can continue a calibrated strip after a
                // rapid drop. Selection and deployment keep the long gate.
                if !health_strip(px, slot.origin)
                    && !(watching && advance.bars[rank].continuing(px, slot.origin, advance.last))
                {
                    return None;
                }
                portrait(px, slot, hero, true).ok()
            });
            let bar = &mut advance.bars[rank];
            let [peak, now, risk] = match tracked {
                Some((Stance::Health, c)) => bar.observe(px, Some(c), advance.last),
                Some((Stance::DimWithHealth, c)) if watching => {
                    bar.dim(px, c, advance.last);
                    [0; 3]
                }
                _ => bar.observe(px, None, advance.last),
            };
            let Some((state, c)) = tracked else {
                return [hero + 1, 0, 0, 0, 0, 0, 0];
            };
            [
                hero + 1,
                state as usize,
                c.x,
                c.bottom - c.width / 2,
                peak,
                now,
                risk,
            ]
        })
    }

    pub(in super::super) fn watch(&self, seq: u64, px: &[u8], advance: &mut Advance) -> String {
        let bars = self.health_rows(px, advance, true);
        format!(r#"{{"seq":{seq},"bars":{bars:?}}}"#)
    }

    pub(in super::super) fn vanguard(&self, seq: u64, px: &[u8], advance: &mut Advance) -> String {
        self.hero(seq, px, advance, 0)
    }

    pub(in super::super) fn hero(
        &self,
        seq: u64,
        px: &[u8],
        advance: &mut Advance,
        rank: usize,
    ) -> String {
        let (state, c, shortcut, issue) = match self
            .heroes
            .as_ref()
            .ok_or(Hold::Ambiguous)
            .and_then(|g| read(px, g, rank, advance.order()))
        {
            Ok((state, c, key)) => (state, c, key, 0),
            Err(issue) => (Stance::Unclear, Card::default(), 0, issue as u8),
        };
        if let Some(selection) = advance.selected.get_mut(rank) {
            if selection.1 < 2 {
                let gap = advance.last.saturating_sub(selection.0);
                let count = if state != Stance::Selected {
                    0
                } else if selection.1 == 1 && (1..=4_500_000).contains(&gap) {
                    2
                } else {
                    1
                };
                *selection = (advance.last, count);
            }
        }
        let bars = self.health_rows(px, advance, false);
        let (state, c, shortcut, issue) = match (self.heroes.as_ref(), bars.get(rank)) {
            (Some(group), Some(row))
                if advance.selected[rank].1 == 2 && row[1] == Stance::Health as usize =>
            {
                (Stance::Health, group[advance.order()[rank]].origin, 0, 0)
            }
            _ => (state, c, shortcut, issue),
        };
        let health = if rank == 0 && state == Stance::Health {
            [bars[0][4], bars[0][5], bars[0][6]]
        } else {
            [0; 3]
        };
        let alert = bars[..rank.min(bars.len())]
            .iter()
            .any(|b| b[1] != Stance::Health as usize || b[6] != 0);
        let index = advance.order().get(rank).map_or(0, |i| i + 1);
        let routes = advance.approaches(matches!(state, Stance::Ready | Stance::Selected));
        let corridors = advance.corridors(&routes);
        let alternate = relief(&routes, advance.radius != 0);
        format!(
            r#"{{"seq":{seq},"hero":{index},"alert":{alert},"stance":{},"issue":{issue},"shortcut":{shortcut},"x":{},"y":{},"alternate":{alternate},"health":{health:?},"corridors":{corridors:?}}}"#,
            state as u8,
            c.x,
            c.bottom.saturating_sub(c.width / 2),
        )
    }
}

// The final pair can arrive seconds after the reserve. Re-evaluate only
// sealed approaches. The caller supplies one bounded observation context,
// never a target position. No unit type or equipment is inferred from motion.
#[derive(Clone, Copy)]
struct Approach {
    lane: u16,
    landing: [u16; 2],
    boundary: [u16; 2],
    depth: u16,
    side: u16,
    motion: u16,
    exposure: u16,
}

// Treat overlapping landing patches and overlapping boundary patches
// conservatively even when the planner gave them different lane labels.
fn near(a: [u16; 2], b: [u16; 2]) -> bool {
    let dx = u32::from(a[0].abs_diff(b[0]));
    let dy = u32::from(a[1].abs_diff(b[1]));
    dx <= 48 && dy <= 36 && 9 * dx * dx + 16 * dy * dy <= 144 * 144
}

// After support, a single, distinct front can replace a lost approach.
// Reject overlapping landings even when they have separate lane labels.
// The original entry and all post-selection vetoes remain with the owner.
fn relief(paths: &[Approach], measured: bool) -> u16 {
    let mut viable = paths.iter().filter(|p| {
        matches!(p.depth, 34 | 56)
            && compare(p.depth, p.motion, p.exposure, measured) == Advice::Follow
    });
    let Some(p) = viable.next() else { return 0 };
    if viable.next().is_some()
        || paths.iter().any(|q| {
            p.lane != q.lane && (near(p.boundary, q.boundary) || near(p.landing, q.landing))
        })
    {
        return 0;
    }
    p.lane
}

fn finish(paths: &[Approach], context: u32, measured: bool) -> Option<[u16; 3]> {
    // 0 is neutral, 1..3 favor a prior advance and 4..6 exclude a retreat.
    let lane = match context {
        0 => None,
        1..=6 => Some(paths.get(((context - 1) % 3) as usize)?),
        _ => return None,
    };
    let mut best = [0; 3];
    let (mut first, mut second) = (0, 0);
    for p in paths {
        // Motion near a drop or a bright flash cannot justify that drop.
        if p.exposure >= 12
            || !matches!(p.depth, 34 | 56 | 74)
            || p.motion < p.exposure + if measured { 16 } else { 24 }
        {
            continue;
        }
        let mut merit = p.motion.min(56) - p.exposure;
        if let Some(prior) = lane {
            if context > 3 {
                // A neighboring label for the same landing area is no escape.
                if p.lane == prior.lane
                    || near(p.boundary, prior.boundary)
                    || near(p.landing, prior.landing)
                {
                    continue;
                }
            } else if p.lane == prior.lane {
                // A recent advance can resolve a close choice, never reopen
                // a noisy edge or outweigh substantially better live evidence.
                merit += 6;
            }
        }
        if merit > first {
            second = first;
            first = merit;
            best = [p.lane, p.depth, p.side];
        } else {
            second = second.max(merit);
        }
    }
    Some(if first >= second + 4 { best } else { [0; 3] })
}

impl Advance {
    pub(in super::super) fn cleanup(&self, context: u32) -> Option<[u16; 3]> {
        let routes = self.approaches(false);
        finish(&routes, context, self.radius != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Entry, W};
    use super::*;

    #[test]
    fn raised_ability_checks_the_deployed_face_after_a_flash() {
        let c = super::super::cell(414, 44);
        let mut px = vec![20; super::super::super::BYTES];
        let mut a = Advance::new(&px, &[], 0);
        let mut deck = Deck::default();
        deck.heroes = Some([369, 414, 458, 502].map(|x| Slot {
            origin: super::super::cell(x, 44),
            face: [[80; 3]; 64], // The roster portrait cannot confirm dimming.
            key: 0,
            header: Header::default(),
        }));
        let paint = |px: &mut [u8], range: std::ops::Range<usize>, color: [u8; 3]| {
            for y in range {
                for x in 397..430 {
                    let i = (y * W + x) * 4;
                    px[i..i + 3].copy_from_slice(&color);
                }
            }
        };
        paint(&mut px, 471..475, [32, 215, 72]);
        paint(&mut px, 494..515, [60, 90, 240]);
        a.selected[0] = (1, 2);
        for i in 1..=4 {
            a.last = i * 1_200_000;
            assert_eq!(deck.health_rows(&px, &mut a, true)[0][1], 3);
        }
        paint(&mut px, 471..475, [20; 3]);
        a.last += 1_200_000;
        assert_eq!(deck.health_rows(&px, &mut a, true)[0][1], 0);
        paint(&mut px, 494..515, [120; 3]);
        paint(&mut px, 471..475, [32, 215, 72]);
        for _ in 0..3 {
            a.last += 1_200_000;
            assert_eq!(
                deck.health_rows(&px, &mut a, true)[0],
                [2, 4, c.x, 514, 0, 0, 0]
            );
        }
    }

    #[test]
    fn separate_inside_activity_from_the_sealed_landing() {
        for (x, y, dx, dy) in [
            (250, 252, 1, 0),
            (710, 252, -1, 0),
            (480, 108, 0, 1),
            (480, 380, 0, -1),
        ] {
            for length in [36, 42, 49] {
                let mut px = vec![0; super::super::super::BYTES];
                let pad = [(x - dx * length) as u16, (y - dy * length) as u16];
                let entry = Entry {
                    point: [pad[0], pad[1], x as u16, y as u16, 99, 18],
                    units: 10,
                };
                let mut a = Advance::new(&px, &[entry], 0);
                let front = a.bands[0][1].center;
                let paint = |px: &mut [u8], [cx, cy]: [u16; 2], r: i32, c: u8| {
                    for j in -r..=r {
                        for i in -r..=r {
                            let at = ((i32::from(cy) + j) as usize * W
                                + (i32::from(cx) + i) as usize)
                                * 4;
                            px[at..at + 3].fill(c);
                        }
                    }
                };
                let inside = [(x + dx * 20) as u16, (y + dy * 20) as u16];
                for (i, c) in [240, 65, 220, 80, 212, 75, 235].into_iter().enumerate() {
                    paint(&mut px, front, 15, c);
                    paint(&mut px, inside, 8, c);
                    if i == 5 {
                        paint(&mut px, pad, 9, 200);
                    }
                    a.observe(&px, (i as u64 + 1) * 950_000);
                    if i == 4 {
                        assert!(a.bands[0][4].signal[3] >= 12);
                        assert_eq!(a.screened, 1);
                        assert_eq!(a.corridors(&a.approaches(true))[0][0], 4);
                        // Cleanup decisions retain the original wall measurement.
                        assert_eq!(a.cleanup(1), Some([0; 3]));
                    }
                    if i >= 5 {
                        assert_eq!(a.screened, 0);
                        assert_eq!(a.corridors(&a.approaches(true))[0][0], 1);
                    }
                }
            }
        }
    }

    #[test]
    fn a_quiet_line_cannot_hide_a_busy_landing() {
        let mut px = vec![0; super::super::super::BYTES];
        let mut a = Advance::new(
            &px,
            &[Entry {
                point: [201, 252, 250, 252, 99, 18],
                units: 10,
            }],
            0,
        );
        let [cx, cy] = a.bands[0][1].center;
        for (i, c) in [240, 65, 220, 80, 212].into_iter().enumerate() {
            for [x, y] in [[cx, cy], [201, 252]] {
                for j in y - 14..=y + 14 {
                    for k in x - 14..=x + 14 {
                        let at = (usize::from(j) * W + usize::from(k)) * 4;
                        px[at..at + 3].fill(c);
                    }
                }
            }
            a.observe(&px, (i as u64 + 1) * 950_000);
        }
        assert_eq!(a.bands[0][4].signal[3], 0);
        assert_eq!(a.screened, 0);
        assert_eq!(a.corridors(&a.approaches(true))[0][0], 1);
    }

    #[test]
    fn only_a_red_continuation_across_the_divider_can_be_scenery() {
        let c = super::super::cell(407, 44);
        let mut px = vec![0; super::super::super::BYTES];
        let line = |p: &mut [u8], y: usize, x: usize, color: [u8; 3]| {
            for j in x..x + 5 {
                let i = (y * W + j) * 4;
                p[i..i + 3].copy_from_slice(&color);
            }
        };
        let red = [21, 51, 205];
        line(&mut px, 476, 412, red);
        line(&mut px, 478, 412, red);
        assert!(partial_strip(&px, c, Header::default()));
        px[477 * W * 4..478 * W * 4].fill(200);
        assert!(!partial_strip(&px, c, Header::default()));
        line(&mut px, 479, 412, red);
        assert!(partial_strip(&px, c, Header::default()));
        line(&mut px, 479, 412, [0; 3]);
        line(&mut px, 478, 412, [18, 220, 57]);
        assert!(partial_strip(&px, c, Header::default()));
        line(&mut px, 478, 412, [0; 3]);
        line(&mut px, 478, 417, red);
        assert!(partial_strip(&px, c, Header::default()));
        line(&mut px, 478, 417, [0; 3]);
        line(&mut px, 476, 396, red);
        line(&mut px, 478, 396, red);
        assert!(partial_strip(&px, c, Header::default()));
    }

    #[test]
    fn reconsider_the_pair_without_reopening_a_retreat() {
        let first = Approach {
            lane: 1,
            landing: [198, 180],
            boundary: [240, 190],
            depth: 34,
            side: 1,
            motion: 32,
            exposure: 2,
        };
        let other = Approach {
            lane: 2,
            landing: [700, 280],
            boundary: [638, 280],
            motion: 33,
            ..first
        };
        let mut paths = [first, other];
        assert_eq!(relief(&paths, true), 0);
        let busy = Approach {
            exposure: 12,
            ..first
        };
        assert_eq!(relief(&[busy, other], true), 2);
        for bad in [
            Approach {
                landing: [197, 181],
                ..other
            },
            Approach {
                boundary: [244, 190],
                ..other
            },
            Approach {
                exposure: 12,
                ..other
            },
            Approach {
                motion: 17,
                ..other
            },
            Approach { depth: 74, ..other },
        ] {
            assert_eq!(relief(&[busy, bad], true), 0);
        }
        let weak = Approach {
            motion: 23,
            ..other
        };
        assert_eq!(relief(&[busy, weak], false), 0);
        assert_eq!(finish(&paths, 0, true), Some([0; 3]));
        assert_eq!(finish(&paths, 1, true), Some([1, 34, 1]));
        assert_eq!(finish(&paths, 4, true), Some([2, 34, 1]));
        assert_eq!(finish(&paths, 3, true), None);
        assert_eq!(finish(&paths, 7, true), None);
        paths[1].boundary = [259, 193];
        assert_eq!(finish(&paths, 4, true), Some([0; 3]));
        paths[1] = Approach {
            landing: [230, 192],
            ..other
        };
        assert_eq!(finish(&paths, 4, true), Some([0; 3]));
        paths[1] = Approach {
            motion: 55,
            ..other
        };
        assert_eq!(finish(&paths, 1, true), Some([2, 34, 1]));
        paths[1].exposure = 12;
        assert_eq!(finish(&paths, 2, true), Some([1, 34, 1]));
        paths[0].depth = 12;
        assert_eq!(finish(&paths, 0, true), Some([0; 3]));
        assert_eq!(finish(&[first], 4, true), Some([0; 3]));
        let weak = Approach {
            motion: 25,
            ..first
        };
        assert_eq!(finish(&[weak], 0, true), Some([1, 34, 1]));
        assert_eq!(finish(&[weak], 0, false), Some([0; 3]));
    }

    #[test]
    fn follow_the_second_line_only_while_it_still_moves() {
        let mut levels = [0; STRIP.len()];
        levels[0] = 123; // exposed end
        levels[3] = 220; // too far
        assert_eq!(screen(&levels, 0, true, None), None);
        levels[7] = 25;
        let cover = screen(&levels, 3, true, None);
        assert_eq!(cover, Some((7, 25)));
        levels[2] = 90;
        levels[7] = 22;
        assert_eq!(screen(&levels, 3, true, cover), Some((7, 22)));
        assert_eq!(screen(&levels, 3, false, cover), Some((2, 90)));
        levels[7] = 0;
        assert_eq!(screen(&levels, 0, true, cover), Some((2, 90)));
        assert_eq!(screen(&levels, 12, true, cover), None);
        levels[2] = 0;
        assert_eq!(screen(&levels, 0, true, cover), None);
    }

    #[test]
    fn weak_evidence_or_an_unknown_scale_can_change_the_choice() {
        assert_eq!(compare(34, 20, 2, true), Advice::Follow);
        assert_eq!(compare(34, 20, 2, false), Advice::Weak);
        assert_eq!(compare(34, 32, 2, false), Advice::Follow);
        assert_eq!(compare(34, 90, 12, true), Advice::Exposed);
        assert_eq!(compare(74, 90, 0, true), Advice::TooFar);
        assert_eq!(compare(0, 90, 0, true), Advice::NoFront);
    }

    #[test]
    fn coverage_requires_two_quiet_matches_on_the_same_side() {
        let start = Some((1, 38));
        let next = Some((2, 34));
        assert_eq!(backing(start, next, 10, false), Some(24));
        assert_eq!(backing(start, next, 11, false), None);
        assert_eq!(backing(start, next, 11, true), Some(23));
        assert_eq!(backing(start, next, 12, true), None);
        assert_eq!(backing(next, start, 0, true), None);
        assert_eq!(backing(start, Some((9, 64)), 0, true), None);
        assert_eq!(backing(None, next, 0, true), None);
    }

    #[test]
    fn a_flash_can_veto_but_cannot_authorize_a_release() {
        let mut px = vec![0; super::super::super::BYTES];
        let mut a = Advance::new(
            &px,
            &[Entry {
                point: [210, 252, 250, 252, 99, 18],
                units: 10,
            }],
            0,
        );
        let paint = |frame: &mut [u8], [x, y]: [u16; 2], value: u8| {
            for y in usize::from(y) - 12..=usize::from(y) + 12 {
                for x in usize::from(x) - 14..=usize::from(x) + 14 {
                    let i = (y * W + x) * 4;
                    frame[i..i + 3].fill(value);
                }
            }
        };
        let inside = a.bands[0][1].center;
        let edge = a.bands[0][4].center;
        for (i, value) in [240, 65, 220, 80, 212].into_iter().enumerate() {
            paint(&mut px, inside, value);
            if i == 4 {
                paint(&mut px, edge, 205);
            }
            a.observe(&px, (i as u64 + 1) * 950_000);
            if i == 0 {
                assert_eq!(a.corridors(&a.approaches(true)), [[0, 0, 1]]);
            }
            if i == 3 {
                assert_eq!(a.corridors(&a.approaches(true)), [[4, 34, 1]]);
                assert_eq!(a.screened, 1);
                assert_eq!(a.cleanup(0), Some([1, 34, 1]));
                assert_eq!(a.cleanup(4), Some([0; 3]));
            }
        }
        assert_eq!(a.screened, 0);
        assert_eq!(a.corridors(&a.approaches(true)), [[1, 34, 1]]);
        assert_eq!(a.cleanup(1), Some([0; 3]));
        a.observe(&px, 10_000_000);
        assert_eq!(a.corridors(&a.approaches(true)), [[0, 0, 1]]);
    }

    #[test]
    fn only_a_full_width_divider_can_separate_terrain_from_status_ink() {
        let c = super::super::cell(407, 44);
        let mut px = vec![0; super::super::super::BYTES];
        let paint = |p: &mut [u8], y: usize, left: usize, right: usize, color: [u8; 3]| {
            for x in left..right {
                let i = (y * W + x) * 4;
                p[i..i + 3].copy_from_slice(&color);
            }
        };
        for y in 475..477 {
            paint(&mut px, y, 390, 425, [30, 165, 121]);
        }
        // A bright local edge must not cancel the original veto.
        paint(&mut px, 477, 160, 800, [155; 3]);
        assert!(health_strip(&px, c));
        assert!(!partial_strip(&px, c, Header::default()));
        paint(&mut px, 476, 390, 425, [30, 165, 112]);
        assert!(partial_strip(&px, c, Header::default()));
        paint(&mut px, 477, 0, W, [155; 3]);
        assert!(!health_strip(&px, c) && !partial_strip(&px, c, Header::default()));
        paint(&mut px, 481, 395, 402, [35, 40, 215]);
        assert!(!health_strip(&px, c) && partial_strip(&px, c, Header::default()));
        for y in 482..484 {
            paint(&mut px, y, 395, 423, [35, 210, 41]);
        }
        assert!(health_strip(&px, c));
        paint(&mut px, 480, 0, W, [155; 3]);
        assert_eq!(super::super::status_start(&px, c), 475);
    }

    #[test]
    fn only_a_framed_painted_corner_moves_with_the_selected_card() {
        let c = super::super::cell(414, 44);
        let mut px = vec![0; super::super::super::BYTES];
        let paint = |p: &mut [u8], y: usize, left: usize, n: usize, color: [u8; 3]| {
            for x in left..left + n {
                let i = (y * W + x) * 4;
                p[i..i + 3].copy_from_slice(&color);
            }
        };
        let red = [24, 55, 199];
        let green = [24, 205, 56];
        paint(&mut px, 477, 0, W, [158; 3]);
        let mut original = px.clone();
        for row in 488..490 {
            paint(&mut original, row, 399, 7, red);
        }
        let header = Header::bind(&original, c);
        paint(&mut px, 480, 398, 33, [228; 3]);
        paint(&mut px, 484, 399, 7, red);
        paint(&mut px, 485, 399, 7, red);
        paint(&mut px, 486, 398, 6, red);
        assert!(partial_strip(&px, c, Header::default()));
        for y in 481..501 {
            paint(&mut px, y, 434, 1, [245; 3]);
        }
        assert_eq!(selection(&px, c), 100);
        assert!(partial_strip(&px, c, Header::default()));
        assert!(!partial_strip(&px, c, header));
        let mut shifted = px.clone();
        for y in 484..=486 {
            paint(&mut shifted, y, 398, 1, [0; 3]);
            paint(&mut shifted, y, 400, 6, red);
        }
        let moved = super::super::cell(413, 44);
        let mut bound = Header::bind(&original, moved);
        bound.confirm(header, moved, c);
        assert!(!partial_strip(&shifted, moved, bound));
        let mut changed_header = header;
        changed_header.confirm(Header::default(), c, c);
        assert!(partial_strip(&px, c, changed_header));
        for (row, x, n, color) in [
            (477, 0, W, [0; 3]),
            (478, 399, 5, red),
            (479, 399, 5, green),
            (480, 409, 1, [0; 3]),
            (481, 398, 33, [225; 3]),
            (482, 399, 5, red),
            (484, 399, 7, green),
            (484, 408, 6, red),
            (485, 399, 7, [0; 3]),
        ] {
            let mut changed = px.clone();
            paint(&mut changed, row, x, n, color);
            assert!(partial_strip(&changed, c, header), "{row} {x}");
        }
        for y in 482..484 {
            paint(&mut px, y, 398, 32, green);
        }
        assert!(health_strip(&px, c));
    }

    #[test]
    fn pale_ground_above_the_wide_bar_cannot_select_two_portraits() {
        let mut px = vec![0; super::super::super::BYTES];
        let paint = |p: &mut [u8], y: usize, left: usize, n: usize| {
            let at = (y * W + left) * 4;
            p[at..at + n * 4].fill(239);
        };
        let left = super::super::cell(357, 61);
        let right = super::super::cell(540, 61);
        paint(&mut px, 437, 341, 30);
        paint(&mut px, 451, 525, 29);
        for c in [left, right] {
            assert!(selection(&px, c) >= 74);
            assert_eq!(hero_stroke(&px, c, c), 0);
            let shifted = Card {
                x: c.x + 1,
                bottom: 531,
                width: 61,
                ..c
            };
            assert_eq!(hero_stroke(&px, c, shifted), 0);
        }
        paint(&mut px, 458, 519, 42);
        assert!(hero_stroke(&px, right, right) >= 74);
        assert_eq!(hero_stroke(&px, left, left), 0);
    }

    #[test]
    fn wide_hero_tracks_the_measured_frame_without_hiding_health() {
        let c = super::super::cell(479, 61);
        let mut px = vec![0; super::super::super::BYTES];
        let paint = |p: &mut [u8], y: usize, x: usize, n: usize, rgb: [u8; 3]| {
            for u in x..x + n {
                let i = (y * W + u) * 4;
                p[i..i + 3].copy_from_slice(&rgb);
            }
        };
        let red = [32, 51, 221];
        paint(&mut px, 454, 0, W, [150; 3]);
        let mut before = px.clone();
        for y in 464..470 {
            paint(&mut before, y, 476, 12, red);
        }
        let header = Header::bind(&before, c);
        assert_eq!(header.divider, 455);
        paint(&mut px, 454, 328, 92, [0; 3]);
        for y in 457..=458 {
            paint(&mut px, y, 459, 41, [245; 3]);
        }
        for y in 461..479 {
            for x in [448, 510] {
                paint(&mut px, y, x, 1, [245; 3]);
            }
        }
        for y in 460..465 {
            paint(&mut px, y, 473, 12, red);
        }
        assert_eq!(header.start(&px, c), 455);
        assert!(!partial_strip(&px, c, header));
        assert!(partial_strip(&px, c, Header::default()));
        let mut single = px.clone();
        paint(&mut single, 457, 459, 41, [0; 3]);
        assert!(!partial_strip(&single, c, header));
        paint(&mut single, 458, 472, 1, [0; 3]);
        assert!(partial_strip(&single, c, header));
        for (y, x, n, color) in [
            (454, 640, 32, [0; 3]),
            (454, 320, 320, [0; 3]),
            (455, 478, 6, red),
            (456, 476, 7, [30, 210, 58]),
            (460, 466, 6, red),
            (461, 476, 7, [30, 210, 58]),
            (459, 459, 41, [245; 3]),
        ] {
            let mut changed = px.clone();
            paint(&mut changed, y, x, n, color);
            assert!(partial_strip(&changed, c, header), "{y} {x}");
        }
        for y in 461..479 {
            paint(&mut px, y, 510, 1, [0; 3]);
        }
        assert!(partial_strip(&px, c, header));
    }

    #[test]
    fn raised_equipment_keeps_the_full_outer_health_veto() {
        let c = super::super::cell(502, 44);
        let mut px = vec![0; super::super::super::BYTES];
        let paint = |p: &mut [u8], y: usize, x: usize, n: usize, rgb: [u8; 3]| {
            for u in x..x + n {
                let i = (y * W + u) * 4;
                p[i..i + 3].copy_from_slice(&rgb)
            }
        };
        let red = [32, 51, 221];
        paint(&mut px, 478, 0, W, [150; 3]);
        let mut before = px.clone();
        for (dy, (x, n)) in [(497, 9), (497, 9), (501, 7), (502, 7), (503, 7), (505, 7)]
            .into_iter()
            .enumerate()
        {
            paint(&mut before, 484 + dy, x, n, red);
        }
        let header = Header::bind(&before, c);
        assert!(!partial_strip(&before, c, header));
        // One segment has 25 of 40 visible divider samples, below
        // either normal detector. The selected card keeps its outline.
        paint(&mut px, 478, 0, 60, [0; 3]);
        paint(&mut px, 480, 489, 27, [245; 3]);
        for y in 483..498 {
            paint(&mut px, y, 523, 1, [181; 3]);
        }
        for y in 483..491 {
            paint(&mut px, y, 481, 1, [181; 3]);
        }
        for (dy, (x, n)) in [(496, 10), (500, 8), (501, 8), (502, 8), (502, 8), (505, 7)]
            .into_iter()
            .enumerate()
        {
            paint(&mut px, 481 + dy, x, n, red);
        }
        assert_eq!(header.start(&px, c), 475);
        assert!(!partial_strip(&px, c, header));
        for (y, x, n, color) in [
            (478, 0, 160, [0; 3]),
            (476, 499, 5, red),
            (479, 500, 5, [30, 210, 58]),
            (481, 496, 6, [30, 210, 58]),
            (480, 499, 1, [0; 3]),
            (484, 488, 6, red),
        ] {
            let mut changed = px.clone();
            paint(&mut changed, y, x, n, color);
            assert!(partial_strip(&changed, c, header), "{y} {x}");
        }
        for y in 483..491 {
            paint(&mut px, y, 481, 1, [0; 3]);
        }
        assert!(partial_strip(&px, c, header));
    }

    #[test]
    fn portrait_shape_and_a_short_bar_have_independent_vetoes() {
        let mut face = [[30, 30, 30]; 64];
        for i in 0..32 {
            if i % 8 >= 4 {
                face[i] = [60, 90, 240];
            }
        }
        assert!(crest(&face));
        let mut swapped = face;
        for row in swapped.chunks_exact_mut(8) {
            row.reverse();
        }
        assert!(!crest(&swapped));
        assert!(!dimmed(&face, &[[42; 3]; 64]));
        assert!(dimmed(
            &face,
            &face.map(|p| if p[2] == 240 { [120; 3] } else { p })
        ));
        let mut px = vec![0; super::super::super::BYTES];
        let c = super::super::cell(407, 44);
        for x in 394..400 {
            let i = (482 * W + x) * 4;
            px[i..i + 3].copy_from_slice(&[50, 56, 214]);
        }
        assert!(!health_strip(&px, c));
        assert!(partial_strip(&px, c, Header::default()));
    }
}
