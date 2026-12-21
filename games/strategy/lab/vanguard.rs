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

fn read(px: &[u8], group: &[Slot; 4]) -> Result<(Stance, Card, u8), Hold> {
    let mut anchors = group.iter().enumerate().filter(|(_, s)| crest(&s.face));
    let (hero, slot) = anchors.next().ok_or(Hold::Ambiguous)?;
    if anchors.next().is_some() {
        return Err(Hold::Ambiguous);
    }
    let c = slot.origin;
    let face = field_portrait(px, c);
    let health = health_strip(px, c);
    let result = if health && dimmed(&slot.face, &face) {
        (Stance::DimWithHealth, c)
    } else {
        if !health && partial_strip(px, c) {
            return Err(Hold::ShortHealth);
        }
        let colors = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
        if !hero_face(1, colors) {
            return Err(Hold::Portrait);
        }
        let live = locate(px, &slot.face, c.width, Some(c));
        if !live.valid()
            || live.x.abs_diff(c.x) > 5
            || live.error >= 95
            || !same_crest(px, slot, &face, live.x)
        {
            return Err(Hold::Portrait);
        }
        let stroke = selection(px, c).max(selection(px, live));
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
    for (index, neighbor) in group.iter().enumerate() {
        if index == hero {
            continue;
        }
        let c = neighbor.origin;
        let face = field_portrait(px, c);
        let colors = palette(px, c.x - c.width / 2, c.bottom - c.width, c.width);
        if !hero_face(index, colors) || distance(&neighbor.face, &face) >= 85 || crest(&face) {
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
fn same_crest(px: &[u8], slot: &Slot, face: &Thumb, found: usize) -> bool {
    if crest(face) {
        return true;
    }
    let c = slot.origin;
    let top = c.bottom - c.width * 5 / 4;
    let Some(rim) = raised_rim(px, c, super::status_start(px, c), top) else {
        return false;
    };
    // The independently located center can round to the adjacent column.
    if found.abs_diff(c.x) > 1 {
        return false;
    }
    [c.x, found]
        .into_iter()
        .flat_map(|x| {
            (0..=top - rim).map(move |rise| Card {
                x,
                bottom: c.bottom - rise,
                ..c
            })
        })
        .map(|card| field_portrait(px, card))
        .min_by_key(|sample| distance(&slot.face, sample))
        .is_some_and(|best| distance(&slot.face, &best) < 59 && crest(&best))
}

// Selecting a skinned portrait raises its painted top inside a white frame.
// Exclude only the red corner below a unique raised rim and a long side rail.
// A real strip above the frame or any green run still vetoes placement.
fn raised_rim(px: &[u8], c: Card, first: usize, top: usize) -> Option<usize> {
    if first <= top.saturating_sub(9) || c.width < 32 || c.width > 52 {
        return None;
    }
    let white = |x, y| pixel(px, x, y).into_iter().all(|v| v > 198);
    let half = c.width * 3 / 8;
    let mut rows = (first + 1..top).filter(|&y| (c.x - half..=c.x + half).all(|x| white(x, y)));
    let rim = rows.next()?;
    if rows.next().is_some() || !(3..=5).contains(&(top - rim)) {
        return None;
    }
    let right = c.x + c.width / 2;
    (right - 2..=right + 2)
        .any(|x| (rim + 3..=rim + 17).filter(|&y| white(x, y)).count() >= 12)
        .then_some(rim)
}

// A translucent divider can carry a one-row red trace of the scenery.
// Discard only the right-hand continuation of that same ink across a
// measured divider. No exception for green, the fill origin or a second row.
fn partial_strip(px: &[u8], c: Card) -> bool {
    let top = c.bottom - c.width * 5 / 4;
    let first = super::status_start(px, c);
    let half = c.width * 3 / 8;
    let rim = raised_rim(px, c, first, top);
    let ink = |x, y| {
        let [b, g, r] = pixel(px, x, y);
        let vivid = g.max(r) > 130 && g.max(r).saturating_sub(b) > 64;
        if vivid && r.abs_diff(g) > 45 {
            i16::from(r) - i16::from(g)
        } else {
            0
        }
    };
    let corner = rim.filter(|&y| {
        let left = c.x - half;
        (left..left + 5).all(|x| ink(x, y + 4) > 0 && ink(x, y + 5) > 0)
    });
    (first..=top + 2).any(|y| {
        let mut run = 0;
        (c.x - half..=c.x + half).any(|x| {
            run = if ink(x, y) != 0 { run + 1 } else { 0 };
            if run < 5 {
                return false;
            }
            if corner.is_some_and(|r| y >= r + 4)
                && x < c.x - c.width / 8
                && (x - 4..=x).all(|u| ink(u, y) > 0)
            {
                return false;
            }
            if y != first || first <= top.saturating_sub(9) || x - 4 <= c.x {
                return true;
            }
            // Require a continuous red patch in the same columns above the
            // bright separator. One extra pixel into the HUD retains the veto.
            !(x - 4..=x).all(|u| {
                ink(u, y) > 0 && (ink(u, y - 2) > 0 || ink(u, y - 3) > 0) && ink(u, y + 1) == 0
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
                    exposure: edge.signal[2].max(edge.signal[3]),
                }
            })
            .collect()
    }

    fn corridors(&self, routes: &[Approach]) -> Vec<[u16; 3]> {
        routes
            .iter()
            .zip(&self.bands)
            .map(|(p, b)| {
                let advice = compare(p.depth, p.motion, b[4].signal[3], self.radius != 0);
                [advice as u16, p.depth, p.side]
            })
            .collect()
    }
}

impl Deck {
    pub(in super::super) fn vanguard(&self, seq: u64, px: &[u8], advance: &mut Advance) -> String {
        let (state, c, shortcut, issue) = match self
            .heroes
            .as_ref()
            .ok_or(Hold::Ambiguous)
            .and_then(|g| read(px, g))
        {
            Ok((state, c, key)) => (state, c, key, 0),
            Err(issue) => (Stance::Unclear, Card::default(), 0, issue as u8),
        };
        let health = advance
            .bar
            .observe(px, (state == Stance::Health).then_some(c), advance.last);
        let routes = advance.approaches(matches!(state, Stance::Ready | Stance::Selected));
        let corridors = advance.corridors(&routes);
        let alternate = relief(&routes, advance.radius != 0);
        format!(
            r#"{{"seq":{seq},"stance":{},"issue":{issue},"shortcut":{shortcut},"x":{},"y":{},"alternate":{alternate},"health":{health:?},"corridors":{corridors:?}}}"#,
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
        assert!(partial_strip(&px, c));
        px[477 * W * 4..478 * W * 4].fill(200);
        assert!(!partial_strip(&px, c));
        line(&mut px, 479, 412, red);
        assert!(partial_strip(&px, c));
        line(&mut px, 479, 412, [0; 3]);
        line(&mut px, 478, 412, [18, 220, 57]);
        assert!(partial_strip(&px, c));
        line(&mut px, 478, 412, [0; 3]);
        line(&mut px, 478, 417, red);
        assert!(partial_strip(&px, c));
        line(&mut px, 478, 417, [0; 3]);
        line(&mut px, 476, 396, red);
        line(&mut px, 478, 396, red);
        assert!(partial_strip(&px, c));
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
                assert_eq!(a.cleanup(0), Some([1, 34, 1]));
                assert_eq!(a.cleanup(4), Some([0; 3]));
            }
        }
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
        assert!(!partial_strip(&px, c));
        paint(&mut px, 476, 390, 425, [30, 165, 112]);
        assert!(partial_strip(&px, c));
        paint(&mut px, 477, 0, W, [155; 3]);
        assert!(!health_strip(&px, c) && !partial_strip(&px, c));
        paint(&mut px, 481, 395, 402, [35, 40, 215]);
        assert!(!health_strip(&px, c) && partial_strip(&px, c));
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
        paint(&mut px, 480, 398, 33, [228; 3]);
        paint(&mut px, 484, 399, 7, red);
        paint(&mut px, 485, 399, 7, red);
        paint(&mut px, 486, 398, 6, red);
        assert!(partial_strip(&px, c));
        for y in 481..501 {
            paint(&mut px, y, 434, 1, [245; 3]);
        }
        assert_eq!(selection(&px, c), 100);
        assert!(!partial_strip(&px, c));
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
            assert!(partial_strip(&changed, c), "{row} {x}");
        }
        for y in 482..484 {
            paint(&mut px, y, 398, 32, green);
        }
        assert!(health_strip(&px, c));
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
        assert!(partial_strip(&px, c));
    }
}
