//! Best-effort opening for a single, already owned private field.
//! A projected edge is a hypothesis, never a deployment receipt.
use super::{boundary, pixel, put, strategy, Source};
use std::time::Instant;

type Point = [u16; 2];

fn distance(a: Point, b: Point) -> i32 {
    let x = i32::from(a[0]) - i32::from(b[0]);
    let y = i32::from(a[1]) - i32::from(b[1]);
    x * x + 2 * y * y
}

fn landing(x: i32, y: i32) -> Point {
    [x.clamp(196, 764) as u16, y.clamp(60, 420) as u16]
}

// A dotted empty slot can have just as many contrast hits as a real
// divider after resampling. Retain the rows to distinguish the two and
// to check paired strokes against each other without re-reading pixels.
#[derive(Clone, Copy, Default)]
struct Stroke {
    rows: u64,
    longest: u8,
}

impl Stroke {
    fn read(px: &[u8], x: usize) -> Self {
        let mut stroke = Self::default();
        let mut run = 0;
        for y in 471..533 {
            stroke.rows <<= 1;
            // Filtering can spread one gutter over two columns. A faint step
            // still needs the original contrast on the same scanline.
            let a = pixel(px, x, y);
            let b = pixel(px, x + 1, y);
            let sharp = super::difference(a, b);
            if sharp > 100
                || (sharp > 60
                    && (super::difference(pixel(px, x - 1, y), b) > 100
                        || (x < 958 && super::difference(a, pixel(px, x + 2, y)) > 100)))
            {
                stroke.rows |= 1;
                run += 1;
                stroke.longest = stroke.longest.max(run);
            } else {
                run = 0;
            }
        }
        stroke
    }

    fn hits(self) -> u32 {
        self.rows.count_ones()
    }

    fn runs(self) -> u32 {
        (self.rows & !(self.rows << 1)).count_ones()
    }

    fn solid(self) -> bool {
        self.longest >= 18 && (self.runs() <= 4 || self.longest >= 32)
    }
}

// A pair of strokes on its own can be a menu. A single campaign card
// needs a troop header, a bright stock label, and the dashed sides of
// two adjacent empty cells. Never turn those placeholders into cards.
fn solo_strip(px: &[u8], strokes: &[Stroke], x: usize, width: usize) -> bool {
    let left = x - width.div_ceil(2);
    let right = left + width;
    if left < 40 || right > 440 || !super::troop_header(px, left, width, 534) {
        return false;
    }
    let top = 534 - width * 5 / 4;
    let ink = (top - 6..=top + 8)
        .flat_map(|y| (x..right - 3).map(move |col| pixel(px, col, y)))
        .filter(|rgb| rgb.iter().all(|&v| v >= 180))
        .take(8)
        .count();
    if ink < 8 {
        return false;
    }
    let dashed = |col: usize| {
        let line = strokes[col];
        (20..=44).contains(&line.hits()) && line.runs() >= 4 && !line.solid()
    };
    (width..=width + width / 4 + 2).any(|pitch| {
        // Allow independent resampling offsets on the two dotted edges.
        (1..=2).all(|n| {
            let at = right + n * pitch;
            (at - 2..=at + 2).any(dashed)
        })
    })
}

// Count observed portraits separately from the prior for a known army.
// Opposing edges of one gutter can be split by a role separator. Join
// them only while their total width is smaller than the narrowest card.
fn visible_cards(px: &[u8]) -> Vec<[usize; 2]> {
    let mut rails = Vec::<(usize, usize)>::new();
    let mut run = None;
    let mut end = 0;
    let mut strokes = [Stroke::default(); 960];
    let mut strength = [0; 960];
    for x in 4..959 {
        let line = Stroke::read(px, x);
        strokes[x] = line;
        if line.hits() >= 40 && line.solid() {
            strength[x] = line.hits();
        }
    }
    for x in 4usize..960 {
        // Suppress shorter portrait details within the gutter, but keep
        // both sides of a divider when they have comparable support.
        let h = strength[x];
        let edge = h > 0
            && !strength[x.saturating_sub(21)..=(x + 21).min(959)]
                .iter()
                .any(|&v| v > h + h / 8);
        if let Some(start) = run {
            if x == 959 || x - end >= 6 {
                if end - start <= 15 {
                    match rails.last_mut() {
                        Some((left, right)) if start - *right <= 16 && end - *left <= 21 => {
                            *right = end;
                        }
                        _ => rails.push((start, end)),
                    }
                }
                run = None;
            }
        }
        if edge {
            run.get_or_insert(x);
            end = x;
        }
    }
    let mut cells = Vec::new();
    let mut push = |left: usize, right: usize| {
        let width = right - left;
        let x = (left + right + 1) / 2;
        if (26..=86).contains(&width) && (20..=940).contains(&x) {
            cells.push([x, width]);
        }
    };
    let center = |i: usize| (rails[i].0 + rails[i].1 + 1) / 2;
    let pitch = |i| center(i + 1) - center(i);
    // A clipped divider still has two vertical sides on the same scanlines.
    // Never invent a rail from pitch alone or extend the search past the HUD.
    let partial = |mid: usize| {
        if !(9..=953).contains(&mid) {
            return None;
        }
        let mut edges = (mid - 5..=mid + 5).filter(|&x| {
            let line = strokes[x];
            (32..40).contains(&line.hits()) && line.solid()
        });
        let (a, b) = (edges.next()?, edges.next_back()?);
        ((strokes[a].rows & strokes[b].rows).count_ones() >= 32).then_some((a, b))
    };
    // Only the two outside borders can fade to a single stroke. Require
    // two consistent neighbours and a measured edge at the expected side.
    let outside = |mid: usize, i: usize| {
        let step = pitch(i);
        // Role separators can widen the next gap by a few pixels.
        let corroborated = (i.saturating_sub(3)..(i + 4).min(rails.len() - 1))
            .any(|j| i != j && step.abs_diff(pitch(j)) <= step.div_ceil(8));
        if !(28..=88).contains(&step) || !corroborated || !(9..=953).contains(&mid) {
            return None;
        }
        partial(mid).or_else(|| {
            (mid - 5..=mid + 5)
                .filter(|&x| {
                    let line = strokes[x];
                    (35..40).contains(&line.hits()) && line.longest >= 16 && line.runs() <= 4
                })
                .max_by_key(|&x| strokes[x].hits())
                .map(|x| (x, x))
        })
    };
    if rails.len() >= 4 {
        if let Some((_, right)) = outside(center(0).saturating_sub(pitch(0)), 0) {
            push(right, rails[0].0);
        }
    }
    for (i, pair) in rails.windows(2).enumerate() {
        let (left, right) = (pair[0].1, pair[1].0);
        // Two dense cards can fit inside the maximum width of one. If two
        // nearby gaps agree on half this pitch, a center click would land
        // on the missing gutter. Require both sides of a partial divider.
        let step = pitch(i).div_ceil(2);
        let doubled = (28..=88).contains(&step)
            && (i.saturating_sub(2)..(i + 3).min(rails.len() - 1))
                .filter(|&j| j != i && pitch(j).abs_diff(step) <= 3)
                .count()
                >= 2;
        if !doubled {
            push(left, right);
            continue;
        }
        if let Some((a, b)) = partial(center(i) + step) {
            push(left, a);
            push(b, right);
        }
    }
    if rails.len() >= 4 {
        let last = rails.len() - 1;
        if let Some((left, _)) = outside(center(last) + pitch(last - 1), last - 1) {
            push(rails[last].1, left);
        }
    }
    match cells.as_slice() {
        &[[x, w]] if rails.len() == 2 && solo_strip(px, &strokes, x, w) => (),
        // Two remaining cards may be separated by a missing divider.
        // Require similar widths unless a troop header supports the pair.
        &[[x, a], [y, b]]
            if a.abs_diff(b) * 6 > a.max(b)
                && !super::troop_header(px, x - a / 2, a, 534)
                && !super::troop_header(px, y - b / 2, b, 534) =>
        {
            cells.clear()
        }
        hand if !(2..=26).contains(&hand.len()) => cells.clear(),
        _ => (),
    }
    cells
}

pub(super) fn single_troop(px: &[u8]) -> Option<super::Card> {
    if home_controls(px) {
        return None;
    }
    match visible_cards(px).as_slice() {
        &[[x, width]] if (29..=86).contains(&width) => Some(super::Card {
            x,
            width,
            bottom: 534,
            error: 0,
            gap: 255,
        }),
        _ => None,
    }
}

#[test]
fn lone_troop_needs_stock_and_two_dashed_placeholders() {
    for w in [36, 44, 54, 68] {
        let mut frame = vec![0; super::BYTES];
        let left = 148;
        let right = left + w;
        let step = w + 6;
        let top = 534 - w * 5 / 4;
        for x in [left, right] {
            for y in 471..533 {
                let pos = 4 * (960 * y + x);
                frame[pos..pos + 8].fill(230);
            }
        }
        let mut paint = |x, y, color: [u8; 3]| {
            let at = 4 * (960 * y + x);
            frame[at..at + 3].copy_from_slice(&color);
        };
        for x in left + 4..left + w / 2 {
            for y in top..top + 6 {
                paint(x, y, [200, 145, 71]);
            }
        }
        for y in 471..533 {
            if y % 8 < 4 {
                paint(right + step, y, [200; 3]);
                paint(right + 2 * step, y, [200; 3]);
            }
        }
        assert!(visible_cards(&frame).is_empty());
        for y in top..top + 4 {
            let pos = 4 * (960 * y + right - 9);
            frame[pos..pos + 12].fill(255);
        }
        let hand = visible_cards(&frame);
        assert_eq!(hand.len(), 1);
        assert!(hand[0][0].abs_diff(left + w / 2) <= 1);
        let source = |seq: u64| Source {
            w: 960,
            h: 540,
            seq,
            stamp: seq * 1_000_000,
            epoch: 1,
            age: 0,
        };
        let mut survey = super::Survey::default();
        for (stage, seq, stock) in [(5, 1, 0), (6, 2, 20)] {
            let reply = survey.sample(stage, source(seq), stock, &frame).unwrap();
            assert!(reply.contains(r#""card":true"#), "{reply}");
        }
        assert!(survey.solo.is_some());
        for y in 471..533 {
            let pos = 4 * (960 * y + right + 2 * step);
            frame[pos..pos + 4].fill(0);
        }
        assert!(visible_cards(&frame).is_empty());
        let lost = survey.sample(1, source(3), 20, &frame).unwrap();
        assert!(lost.contains(r#""card":false,"pitch":0"#), "{lost}");
        let mut fresh = super::Survey::default();
        let reply = fresh.sample(5, source(1), 0, &frame).unwrap();
        assert!(reply.contains(r#""card":false"#), "{reply}");
    }
}

#[test]
fn scaled_dashes_are_not_unit_cards_and_unequal_menu_columns_are_not_a_pair() {
    let line = |px: &mut [u8], x: usize, period: usize| {
        for y in 471..533 {
            if y % period < 5 {
                let pos = 4 * (960 * y + x);
                px[pos..pos + 8].fill(230);
            }
        }
    };
    let mut px = vec![0; super::BYTES];
    for x in [240, 284, 328] {
        line(&mut px, x, 1);
    }
    for x in [372, 416] {
        line(&mut px, x, 7); // More than 40 hits, but no continuous side.
    }
    assert_eq!(visible_cards(&px), [[262, 42], [306, 42]]);
    px.fill(0);
    for x in [136, 176, 250] {
        line(&mut px, x, 1);
    }
    assert!(visible_cards(&px).is_empty());
}

#[test]
fn a_soft_gutter_needs_full_contrast_across_its_shoulders() {
    for ridge in [25, 48] {
        let mut frame = vec![0; super::BYTES];
        for x in [220, 264, 308] {
            for y in 477..533 {
                let start = 4 * (y * 960 + x);
                for (i, value) in [25, ridge, 25].into_iter().enumerate() {
                    frame[start + 4 * i..start + 4 * i + 3].fill(value);
                }
            }
        }
        let hand = visible_cards(&frame);
        if ridge == 25 {
            assert!(hand.is_empty());
        } else {
            assert_eq!(hand, [[243, 41], [287, 41]]);
        }
    }
}

#[test]
fn resampling_can_leave_one_solid_outer_edge_but_no_internal_gutter() {
    let mut px = vec![0; super::BYTES];
    for x in [200, 244, 288, 332] {
        for y in 477..533 {
            let at = 4 * (960 * y + x);
            px[at..at + 8].fill(236);
        }
    }
    for y in 495..531 {
        px[4 * (960 * y + 156)..4 * (960 * y + 200)].fill(70);
        px[4 * (960 * y + 334)..4 * (960 * y + 378)].fill(70);
    }
    let hand = visible_cards(&px);
    assert_eq!(hand.len(), 5);
    assert!(hand[0][0].abs_diff(178) <= 1 && hand[4][0].abs_diff(356) <= 1);
}

#[test]
fn dense_hand_never_uses_an_obscured_gutter_as_a_card_center() {
    for (n, pitch) in [(4, 60), (21, 42), (26, 34)] {
        let base = (960 - n * pitch) / 2;
        for missing in [0, 1, n / 2, n - 1, n] {
            for height in [0, 20, 35, 54] {
                let mut frame = vec![0; super::BYTES];
                for i in 0..=n {
                    let x = base + i * pitch;
                    let h = if i == missing { height } else { 54 };
                    for y in 533 - h..533 {
                        frame[4 * (y * 960 + x)..4 * (y * 960 + x + 2)].fill(236);
                    }
                }
                let hand = visible_cards(&frame);
                let lost = if missing == 0 || missing == n { 1 } else { 2 };
                assert_eq!(hand.len(), if height < 32 { n - lost } else { n });
                for [x, width] in hand {
                    assert!(width.abs_diff(pitch) <= 3);
                    assert!(((x - base) % pitch).abs_diff(pitch / 2) <= 1);
                }
            }
        }
    }
}

#[test]
fn staggered_strokes_and_a_single_edge_cannot_restore_a_divider() {
    // At 42 px pitch a merged pair still fits under the single-card limit.
    // Neighbouring full-height dividers bracket the missing one at x=484.
    for staggered in [false, true] {
        let mut frame = vec![0; super::BYTES];
        for x in [400, 442, 526, 568, 610] {
            for y in 477..533 {
                frame[4 * (y * 960 + x)..4 * (y * 960 + x + 2)].fill(236);
            }
        }
        // One bright transition near the projected center, with either
        // no partner or one on a different set of rows.
        for y in 480..525 {
            let left = if y < 515 { 70 } else { 0 };
            let right = if staggered && y >= 490 { 70 } else { 0 };
            let at = 4 * (y * 960 + 484);
            frame[at..at + 8].fill(left);
            frame[at + 8..at + 4 * 42].fill(left + right);
        }
        let hand = visible_cards(&frame);
        assert_eq!(hand.len(), 3);
        assert!(hand.iter().all(|[x, _]| x.abs_diff(484) > 30));
    }
}

#[test]
fn observed_cards_do_not_inherit_missing_units_from_the_profile() {
    for (count, pitch) in [
        (0, 40),
        (1, 50),
        (3, 60),
        (4, 56),
        (8, 70),
        (11, 42),
        (14, 44),
        (15, 61),
    ] {
        let mut frame = vec![0; super::BYTES];
        let first = (960 - count * pitch) / 2;
        for i in 0..=count {
            let a = first + i * pitch;
            for y in 477..533 {
                frame[4 * (y * 960 + a)..4 * (y * 960 + a + 2)].fill(236);
            }
        }
        let visible = visible_cards(&frame);
        assert_eq!(visible.len(), if count < 2 { 0 } else { count });
        for (i, [x, w]) in visible.into_iter().enumerate() {
            assert!(x.abs_diff(first + i * pitch + pitch / 2) <= 1);
            assert!(w.abs_diff(pitch) <= 3);
        }
    }
}

// Preserve the actual center of each observed cell, including the two
// short margins at the ends. A missed separator only affects that cell.
fn slots(bar: Option<&strategy::ruler::Ruler>, stock: u16) -> (bool, Vec<[usize; 2]>) {
    let pitch = bar.map_or(0, |r| (usize::from(r.step_tenths) + 5) / 10);
    let rails = bar.map_or(&[][..], |r| r.rails.as_slice());
    let wide = if rails.len() >= 7 && (30..=75).contains(&pitch) {
        pitch > 50
    } else {
        stock != 17
    };
    let nominal = if wide { 61 } else { 44 };
    let step = if pitch.abs_diff(nominal) <= 6 {
        pitch
    } else {
        nominal
    };
    let wide_centers = [
        42, 102, 163, 225, 292, 357, 418, 479, 540, 604, 665, 726, 787, 848, 909,
    ];
    let cell = |guess: usize| {
        rails
            .windows(2)
            .filter_map(|pair| {
                let (l, r) = (usize::from(pair[0]), usize::from(pair[1]));
                let mid = (l + r) / 2;
                ((r - l).abs_diff(step) <= 7 && mid.abs_diff(guess) <= step / 4).then_some(mid)
            })
            .min_by_key(|mid| mid.abs_diff(guess))
    };
    // Removing one spell recentres the entire wide strip by half a cell.
    // Require support on both flanks and across the middle. A missing divider
    // on the long strip must not relocate the siege card and all four heroes.
    let half = step / 2;
    let compact = wide && {
        let fit = |range: std::ops::Range<usize>, shift: usize| {
            wide_centers[range]
                .iter()
                .filter(|&&x| cell(x + shift).is_some())
                .count()
        };
        fit(0..4, half) >= 2
            && fit(4..9, half) >= 2
            && fit(9..14, half) >= 3
            && fit(0..14, half) >= fit(0..14, 0) + 4
    };
    let n = if wide && !compact { 15 } else { 14 };
    let start = (960 - n * step.min(nominal + 1)) / 2;
    let centers = (0..n)
        .map(|i| {
            let guess = if wide {
                wide_centers[i] + if compact { half } else { 0 }
            } else {
                start + i * step.min(nominal + 1) + step / 2
            };
            let measured = cell(guess).or_else(|| {
                // With one missing divider, anchor to the surviving side.
                // The reinforcement gutter can exceed a nominal half-step.
                if !compact {
                    return None;
                }
                rails
                    .iter()
                    .map(|&x| usize::from(x))
                    .filter(|&x| x.abs_diff(guess).abs_diff(half) <= step / 5)
                    .map(|x| if x < guess { x + half } else { x - half })
                    .min_by_key(|x| x.abs_diff(guess))
            });
            [measured.unwrap_or(guess).clamp(24, 936), step - 4]
        })
        .collect();
    (wide, centers)
}

// Texture clusters inside the outline are potential targets. Avoid claiming
// a specific building identity or relying on one terrain color.
fn targets(px: &[u8], perimeter: &[[u16; 3]]) -> Vec<Point> {
    if perimeter.is_empty() {
        return Vec::new();
    }
    let mut peaks = Vec::new();
    for y in (90..404).step_by(18) {
        let section = perimeter.iter().min_by_key(|p| p[0].abs_diff(y as u16));
        for x in (185..785).step_by(20) {
            if let Some(&[row, left, right]) = section {
                if row.abs_diff(y as u16) > 10 || x < left as usize + 9 || x + 9 > right as usize {
                    continue;
                }
            }
            let mut strength = 0;
            for v in (y - 7..=y + 7).step_by(3) {
                for u in (x - 7..=x + 7).step_by(3) {
                    let a = pixel(px, u, v);
                    for b in [pixel(px, u + 3, v), pixel(px, u, v + 3)] {
                        strength += a
                            .iter()
                            .zip(b)
                            .map(|(&l, r)| u32::from(l.abs_diff(r)))
                            .sum::<u32>()
                            .min(360);
                    }
                }
            }
            if strength >= 3200 {
                peaks.push((strength, [x as u16, y as u16]))
            }
        }
    }
    peaks.sort_unstable_by(|a, b| b.cmp(a));
    let mut result = Vec::new();
    for (_, p) in peaks {
        if result.iter().all(|&q| distance(p, q) > 32 * 32) {
            result.push(p)
        }
        if result.len() == 48 {
            break;
        }
    }
    result
}

// A fragment too short for the silhouette still blocks its landing disk.
impl boundary::Ground<'_> {
    fn clear(&self, x: usize, y: usize) -> bool {
        use super::boundary::RADIUS;
        if self.red.is_empty() || !(196..=764).contains(&x) || !(60..=420).contains(&y) {
            return false;
        }
        // The bottommost disk touches one pixel beyond the silhouette pass.
        if y == 420 && boundary::stroke(self.pixels, x, y + RADIUS) {
            return false;
        }
        for row in y - RADIUS..=y + RADIUS {
            let span = (RADIUS * RADIUS - row.abs_diff(y).pow(2)).isqrt();
            let at = row * super::W + x;
            if self.red[at - span..=at + span].contains(&1) {
                return false;
            }
        }
        true
    }
}

// The standard sensor already checks red clearance and the outer half-plane.
// Where a narrow or textured strip fails its floor test, fit the *visible*
// isometric sides. A partial inner court or a bare screen corner is not a side.
fn projected(ground: &boundary::Ground<'_>, rim: &[[u16; 3]]) -> Vec<Point> {
    let px = ground.pixels;
    let mut ranked = Vec::new();
    for (column, sign) in [(1, -1i32), (2, 1)] {
        for slope in [-1, 1] {
            let depth = |r: &[u16; 3]| {
                sign * 3 * (i32::from(r[column]) - 480) + slope * 4 * (i32::from(r[0]) - 240)
            };
            // Keep the most external supported depth. A detached outer
            // witness must not cause us to fall back to a shallower court.
            let mut side: Vec<_> = rim.iter().filter(|r| depth(r) >= 680).collect();
            side.sort_unstable_by_key(|r| r[0]);
            // The sensor samples every fourth row. Allow a single missing
            // sample, but never combine detached fragments or duplicate rows.
            let backed = |d: i32, at: u16| {
                let mut first = 0;
                let mut last = None::<u16>;
                let mut count = 0;
                for r in side.iter().filter(|r| (depth(r) - d).abs() <= 19) {
                    let y = r[0];
                    if last == Some(y) {
                        continue;
                    }
                    if last.is_none_or(|p| y - p > 8) {
                        first = y;
                        count = 0;
                    }
                    last = Some(y);
                    count += 1;
                    if count >= 5 && (first..=y).contains(&at) {
                        return true;
                    }
                }
                false
            };
            let Some(support) = side
                .iter()
                .map(|r| depth(r))
                .filter(|&d| side.iter().filter(|r| (depth(r) - d).abs() <= 19).count() >= 5)
                .max()
            else {
                continue;
            };
            // Votes anchor a real side, but a shorter outer ledge can still
            // block it. Keep the candidate outside every observed parallel
            // edge. The (3,4) normal has length five, so a horizontal shift
            // of 15 pixels used to leave just nine pixels of normal distance.
            let outside = side.iter().map(|r| depth(r)).max().unwrap() + 5 * 18;
            for r in &side {
                if (depth(r) - support).abs() > 36 || !backed(support, r[0]) {
                    continue;
                }
                let y = usize::from(r[0]);
                if !(60..=420).contains(&y) {
                    continue;
                }
                for advance in [30, 34, 39, 44, 50] {
                    let x = i32::from(r[column]) + sign * advance;
                    if !(196..=764).contains(&x) || depth(r) + 3 * advance < outside {
                        continue;
                    }
                    // Veto shoulders that run into another visible section.
                    if rim
                        .iter()
                        .any(|q| q[0].abs_diff(r[0]) <= 8 && sign * (x - i32::from(q[column])) < 6)
                    {
                        continue;
                    }
                    let x = x as usize;
                    let mut smooth = 0;
                    let mut middle = 0;
                    for v in (y - 9..=y + 9).step_by(3) {
                        for u in (x - 9..=x + 9).step_by(3) {
                            let p = pixel(px, u, v);
                            let delta = super::difference(p, pixel(px, u + 2, v))
                                .max(super::difference(p, pixel(px, u, v + 2)));
                            if delta < 83 {
                                smooth += 1;
                                if u.abs_diff(x) <= 3 && v.abs_diff(y) <= 3 {
                                    middle += 1;
                                }
                            }
                        }
                    }
                    if smooth >= 29 && middle >= 6 && ground.clear(x, y) {
                        ranked.push((3 * smooth + 4 * middle - advance, [x as u16, r[0]]));
                    }
                }
            }
        }
    }
    ranked.sort_unstable_by(|a, b| b.cmp(a));
    let mut out = Vec::new();
    for (_, p) in ranked {
        if out.iter().all(|&q| distance(p, q) >= 20 * 20) {
            out.push(p);
        }
        if out.len() == 64 {
            break;
        }
    }
    out
}

fn entry_points(
    ground: &boundary::Ground<'_>,
    sites: &[strategy::Site],
    perimeter: &[[u16; 3]],
) -> (u8, Vec<Point>) {
    let points: Vec<_> = sites
        .iter()
        .filter(|s| (195..=765).contains(&s[0]) && (58..=422).contains(&s[1]))
        .map(|s| [s[0], s[1]])
        .collect();
    if !points.is_empty() {
        return (0, points);
    }
    let points = projected(ground, perimeter);
    (if points.is_empty() { 2 } else { 1 }, points)
}

// Texture maxima are only hypotheses. Use the same distance and local
// radius for the score and for the hints shown on the coarse Studio map.
fn radius(wide: bool) -> i32 {
    if wide {
        175
    } else {
        94
    }
}

fn approach(p: Point, peaks: &[Point], span: i32) -> Option<(Point, i32)> {
    peaks
        .iter()
        .map(|&q| (q, distance(p, q)))
        .min_by_key(|&(_, d)| d)
        .filter(|&(_, d)| d < span * span)
}

const DISTINCT: i32 = 48 * 48;

fn approaches(row: &[Point], peaks: &[Point], wide: bool) -> Vec<[u16; 3]> {
    let span = radius(wide);
    let mut used = Vec::new();
    let mut hints = Vec::new();
    for (i, &p) in row.iter().enumerate() {
        if distance(p, row[0]) > span * span {
            continue;
        }
        let Some((q, _)) = approach(p, peaks, span) else {
            continue;
        };
        if used.iter().any(|&a| distance(a, q) < DISTINCT) {
            continue;
        }
        if let Some([x, y]) = super::map_cell(q[0], q[1]) {
            hints.push([i as u16, x, y]);
            used.push(q);
        }
    }
    hints
}

fn route(points: &[Point], peaks: &[Point], wide: bool) -> (Vec<Point>, Vec<Point>, usize) {
    let mut unique = Vec::with_capacity(points.len());
    for &p in points {
        if !unique.contains(&p) {
            unique.push(p);
        }
    }
    let points = unique.as_slice();
    if points.is_empty() {
        return (Vec::new(), Vec::new(), 0);
    }
    // Match Get-AssaultEntry's fixed-origin ellipse. A texture hint cannot
    // displace a usable line with one isolated point. Rank by realizable
    // opening width first, then retain the existing target-quality heuristic.
    let span = radius(wide);
    let cap = if wide { 7 } else { 3 };
    let eligible = |p: Point, q: Point| distance(p, q) <= span * span;
    let coverage = |p: Point| points.iter().filter(|&&q| eligible(p, q)).count().min(cap);
    let quality = |p: Point| {
        let coverage = points
            .iter()
            .filter(|&&q| distance(p, q) < 170 * 170)
            .count() as i32;
        let mut nearby = peaks.iter().map(|&q| distance(q, p)).collect::<Vec<_>>();
        nearby.sort_unstable();
        let travel = nearby.iter().take(4).map(|d| d.min(&60000)).sum::<i32>();
        coverage * if wide { 4200 } else { 1200 } - travel
    };
    // Compare ordered openings, not whole simulated battles. Every origin
    // can lead to each distinct reachable second landing. A lone origin
    // has just one option. Cache the expensive texture score per position.
    let scores: Vec<_> = points.iter().copied().map(quality).collect();
    let near: Vec<_> = points.iter().map(|&p| approach(p, peaks, span)).collect();
    // Two distant landings can still converge on one patch. On a wide
    // opening reward a separate, nearby approach. The more remote of the
    // two limits the bonus to at most one ordinary spacing term.
    let spread = |i: usize, j: usize| {
        let gap = distance(points[i], points[j]);
        if let (true, Some((a, da)), Some((b, db))) = (wide, near[i], near[j]) {
            let apart = distance(a, b);
            if apart >= DISTINCT {
                return gap + apart.min(span * span - da.max(db));
            }
        }
        gap
    };
    let mut best = None;
    let mut compared = 0;
    for (i, &origin) in points.iter().enumerate() {
        let width = coverage(origin);
        for (j, &next) in points.iter().enumerate() {
            if (i == j) != (width == 1) || !eligible(origin, next) {
                continue;
            }
            // Width always wins over a nearby texture peak. Fan out on a
            // wide line, keep a focused pair close to the same front.
            let spacing = if wide {
                spread(i, j)
            } else {
                -distance(origin, next)
            };
            let score = (width, 3 * scores[i] + scores[j] + spacing);
            compared += 1;
            if best.is_none_or(|(previous, _, _)| score >= previous) {
                best = Some((score, i, j));
            }
        }
    }
    let (_, first, second) = best.unwrap();
    let center = points[first];
    let mut order = vec![first];
    if first != second {
        order.push(second);
    }
    while order.len() < cap {
        let next = (0..points.len())
            .filter(|&i| eligible(points[i], center) && !order.contains(&i))
            .max_by_key(|&i| order.iter().map(|&j| spread(i, j)).min().unwrap());
        if let Some(i) = next {
            order.push(i);
        } else {
            break;
        }
    }
    let mut row: Vec<_> = order.into_iter().map(|i| points[i]).collect();
    // Keep a separately observed alternate for recovery. When a usable
    // line exists, do not append an isolated probe: with unknown stock the
    // consumer can start at any row position, including the alternate.
    if row.len() < 7 {
        if let Some(&p) = points
            .iter()
            .filter(|&&p| {
                !eligible(p, center)
                    && !row.contains(&p)
                    && (row.len() < 3 || row.iter().filter(|&&q| eligible(p, q)).count() >= 2)
            })
            .max_by_key(|&&p| distance(p, center))
        {
            row.push(p);
        }
    }
    let mut aims = peaks.to_vec();
    aims.sort_unstable_by_key(|&q| distance(q, center));
    aims.truncate(5);
    while aims.len() < 5 {
        let p = row[aims.len() % row.len()];
        let depth = 28 + aims.len() as i32 * 8;
        aims.push(landing(
            i32::from(p[0]) + (480 - i32::from(p[0])) * depth / 100,
            i32::from(p[1]) + (240 - i32::from(p[1])) * depth / 100,
        ));
    }
    (row, aims, compared)
}

// A fixed-size set of color samples, retained only for this field. Do not
// compare against the pre-zoom view. Do not return or store the samples.
pub(super) struct Front {
    row: Vec<Point>,
    initial: Vec<[u8; 3]>,
    previous: Option<Vec<[u8; 3]>>,
}

impl Front {
    fn sample(px: &[u8]) -> Vec<[u8; 3]> {
        (0..420)
            .step_by(4)
            .flat_map(|y| (0..960).step_by(4).map(move |x| pixel(px, x, y)))
            .collect()
    }

    pub(super) fn observe(&mut self, seq: u64, index: usize, px: &[u8]) -> Option<String> {
        let entry = *self.row.get(index)?;
        let current = Self::sample(px);
        let last = self.previous.as_ref().unwrap_or(&self.initial);
        let mut candidates = Vec::new();
        // Prefer live movement near the approach, including a flank, and
        // downweight changes left behind by a wave that has already moved on.
        for y in (84..=360).step_by(16) {
            for x in (196..=764).step_by(16) {
                let p = [x as u16, y as u16];
                let d = distance(p, entry);
                let mut changed = 0;
                let mut fresh = 0;
                for v in (y - 28..=y + 28).step_by(4) {
                    for u in (x - 28..=x + 28).step_by(4) {
                        let j = (v / 4) * 240 + u / 4;
                        changed += i32::from(super::difference(current[j], self.initial[j]) >= 122);
                        fresh += i32::from(super::difference(current[j], last[j]) >= 122);
                    }
                }
                let activity = (changed + fresh * 3) * 1000 / 900;
                let relevance = activity * 2 + 120 - (d / 450).min(360);
                candidates.push((relevance, activity, p));
            }
        }
        candidates.sort_unstable_by(|a, b| b.cmp(a));
        let mut chosen = Vec::new();
        let mut score = Vec::new();
        for (_, activity, point) in candidates {
            if chosen.iter().all(|&q| distance(q, point) >= 67 * 67) {
                chosen.push(point);
                score.push(activity);
                if chosen.len() == 5 {
                    break;
                }
            }
        }
        self.previous = Some(current);
        Some(format!(
            r#"{{"seq":{seq},"aim":{chosen:?},"activity":{score:?}}}"#
        ))
    }
}

// The two large gold home buttons and the backpack also have vertical
// edges. Do not rank the scenery or manufacture an army from them.
// This is a read-only scene hint. Navigation still reads both labels.
pub(super) fn home_controls(px: &[u8]) -> bool {
    [12, 866].into_iter().all(|left| {
        let (mut gold, mut icon, mut caption) = (0, 0, 0);
        for y in 454..531 {
            for x in left..left + 82 {
                let [b, g, r] = pixel(px, x, y);
                if r > 172 && g.saturating_sub(b) > 32 && r.saturating_sub(g) > 19 {
                    gold += 1;
                } else if b > 206 && g > 214 && r > 215 {
                    if y <= 501 {
                        icon += 1;
                    } else if y >= 510 {
                        caption += 1;
                    }
                }
            }
        }
        gold >= 2800 && icon >= 32 && caption >= 80
    })
}

#[test]
fn home_needs_two_labelled_buttons_and_exposes_no_army() {
    let mut px = vec![0; super::BYTES];
    for left in [12, 866] {
        for y in 454..531 {
            for x in left..left + 82 {
                let i = (960 * y + x) * 4;
                let white = (470..484).contains(&y) && x < left + 18
                    || (514..522).contains(&y) && x < left + 36;
                px[i..i + 3].copy_from_slice(if white { &[240; 3] } else { &[30, 180, 236] });
            }
        }
        assert_eq!(home_controls(&px), left == 866);
    }
    let source = Source {
        w: 960,
        h: 540,
        seq: 1,
        epoch: 1,
        stamp: 1,
        age: 0,
    };
    let (result, front) = read(source, &px, 17, 1);
    assert!(front.row.is_empty());
    assert!(result.contains(r#""home":true"#));
    assert!(result.contains(r#""cards":[],"visible":[],"row":[]"#));
    for y in 510..531 {
        px[4 * (y * 960 + 866)..4 * (y * 960 + 948)].fill(0);
    }
    assert!(!home_controls(&px));
}

pub(super) fn read(source: Source, px: &[u8], stock: u16, variant: u8) -> (String, Front) {
    let start = Instant::now();
    if home_controls(px) {
        let map: [[u32; 5]; 16] = std::array::from_fn(|i| [i as u32, 0, 0, 0, 0]);
        let us = start.elapsed().as_micros().max(1);
        let seq = source.seq;
        let result = format!(
            r#"{{"seq":{seq},"home":true,"known":false,"wide":false,"measured":false,"cards":[],"visible":[],"row":[],"aim":[],"edge":2,"routes":0,"us":{us},"map":{map:?}}}"#
        );
        return (
            result,
            Front {
                row: Vec::new(),
                initial: Vec::new(),
                previous: None,
            },
        );
    }
    let mut edge = [0; 16];
    let ((sites, perimeter, _, _), ground) = boundary::scan(px, &mut edge);
    let (mut kind, points) = entry_points(&ground, &sites, &perimeter);
    let measured = kind == 0;
    let peaks = targets(px, &perimeter);
    let (mut row, aim, routes) = route(&points, &peaks, variant == 1);
    let approaches = approaches(&row, &peaks, variant == 1);
    // A single measured point can sit on an unplayable strip of scenery.
    // Keep it first. Offer a few alternatives only along supported sides.
    if measured && row.len() < 3 {
        let options = projected(&ground, &perimeter);
        let before = row.len();
        while row.len() < 5 {
            let nearest = |p| row.iter().map(|&q| distance(p, q)).min().unwrap();
            let Some(p) = options
                .iter()
                .copied()
                .filter(|&p| nearest(p) > 18 * 18)
                .max_by_key(|&p| nearest(p))
            else {
                break;
            };
            row.push(p);
        }
        if row.len() > before {
            kind = 1;
        }
    }
    let bar = source.read_bar(px);
    let known = bar.as_ref().is_some_and(|r| r.rails.len() >= 7);
    let (wide, cards) = slots(bar.as_ref(), stock);
    let visible = visible_cards(px);
    let mut selected = [0; 16];
    let mut possible = [0; 16];
    let mut target = [0; 16];
    for p in &peaks {
        put(&mut target, p[0], p[1]);
    }
    for p in points.iter().chain(&row) {
        put(&mut possible, p[0], p[1]);
    }
    if let Some(&[x, y]) = row.first() {
        put(&mut selected, x, y);
    }
    let map: [[u32; 5]; 16] =
        std::array::from_fn(|i| [i as u32, edge[i], target[i], possible[i], selected[i]]);
    let us = start.elapsed().as_micros().max(1);
    let seq = source.seq;
    let result = format!(
        r#"{{"seq":{seq},"known":{known},"wide":{wide},"measured":{measured},"cards":{cards:?},"visible":{visible:?},"row":{row:?},"aim":{aim:?},"edge":{kind},"routes":{routes},"approaches":{approaches:?},"us":{us},"map":{map:?}}}"#
    );
    (
        result,
        Front {
            row,
            initial: Front::sample(px),
            previous: None,
        },
    )
}

#[test]
fn follows_an_advancing_wave_without_rewriting_the_entry() {
    let mut px = vec![0; 960 * 540 * 4];
    let row = vec![[492, 216]];
    let mut front = Front {
        row,
        initial: Front::sample(&px),
        previous: None,
    };
    assert!(front.observe(0, 7, &px).is_none());
    for x in [240, 640] {
        for y in 180..264 {
            px[(y * 960 + x) * 4..(y * 960 + x + 90) * 4].fill(200);
        }
        let status = front.observe(1, 0, &px).unwrap();
        let best: usize = status
            .split("[[")
            .nth(1)
            .unwrap()
            .split(',')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!((x..=x + 90).contains(&best));
    }
}

#[cfg(test)]
fn terrain(px: &[u8]) -> boundary::Ground<'_> {
    boundary::scan(px, &mut [0; 16]).1
}

#[test]
fn retry_points_stay_beyond_a_supported_rim_and_avoid_textured_buildings() {
    let mut px = vec![0u8; 960 * 540 * 4];
    let rim: Vec<_> = (0..20u16)
        .map(|i| [90 + 3 * i, 302 - 4 * i, 658 + 4 * i])
        .collect();
    let (kind, all) = entry_points(&terrain(&px), &[], &rim);
    assert_eq!(kind, 1);
    assert!(all.len() >= 4);
    for wide in [true, false] {
        let (row, _, _) = route(&all, &[], wide);
        assert!(row.iter().all(|p| all.contains(p)));
        for [x, y] in row {
            let q = rim.iter().find(|r| r[0] == y).unwrap();
            assert!(x + 12 < q[1] || x > q[2] + 12);
        }
    }
    for y in 55..200 {
        for x in 150..350 {
            let i = (y * 960 + x) * 4;
            px[i..i + 3].fill(if x % 4 < 2 { 255 } else { 0 });
        }
    }
    let right = projected(&terrain(&px), &rim);
    assert!(!right.is_empty() && right.iter().all(|p| p[0] > 480));
    for r in [&rim[..4], &[], &[[230, 268, 702]][..]] {
        assert_eq!(entry_points(&terrain(&px), &[], r), (2, vec![]));
    }
    let good = [[211, 108, 243, 108, 98, 20]];
    assert_eq!(
        entry_points(&terrain(&px), &good, &rim),
        (0, vec![[211, 108]])
    );
}

#[test]
fn lost_dividers_do_not_shift_the_siege_or_swallow_the_last_spell() {
    let r = strategy::ruler::Ruler {
        step_tenths: 612,
        intervals: 10,
        matched: 10,
        height: 70,
        rails: vec![
            72, 131, 196, 256, 323, 391, 510, 572, 637, 693, 758, 818, 882,
        ],
    };
    let (wide, cells) = slots(Some(&r), 0);
    assert!(wide);
    assert_eq!(cells[4][0], 289);
    assert_eq!(cells[7][0], 479);
    assert_eq!(cells[14][0], 909);
    assert_eq!(slots(None, 17).1.len(), 14);
}

#[test]
fn a_centered_five_spell_strip_moves_every_role_together() {
    let mut bar = strategy::ruler::Ruler {
        step_tenths: 605,
        intervals: 14,
        matched: 14,
        height: 63,
        rails: vec![
            44, 101, 162, 223, 287, 355, 419, 480, 542, 603, 667, 727, 792, 855, 912,
        ],
    };
    for missing in 0..bar.rails.len() {
        let rail = bar.rails.remove(missing);
        let (wide, hand) = slots(Some(&bar), 8);
        assert!(wide);
        assert_eq!(hand.len(), 14);
        for (c, x) in hand.iter().zip([
            71, 133, 193, 253, 320, 389, 450, 511, 572, 637, 699, 759, 826, 887,
        ]) {
            assert!(c[0].abs_diff(x) < 9);
        }
        bar.rails.insert(missing, rail);
    }
    assert_eq!(slots(Some(&bar), 0).1.len(), 14);
    bar.rails.truncate(9);
    assert_eq!(slots(Some(&bar), 8).1.len(), 15);
}

#[test]
fn a_new_dense_target_group_changes_the_entry() {
    let points = [[200, 230], [760, 220], [265, 140], [700, 130]];
    for x in [210, 750] {
        let (row, _, _) = route(&points, &[[x, 224], [x, 186]], true);
        assert_eq!(row[0][0] < 480, x < 480);
    }
}

#[cfg(test)]
mod opening_geometry {
    use super::*;

    #[test]
    fn counts_only_distinct_reachable_openings_and_changes_the_first_pair() {
        let points = [[210, 230], [250, 230], [300, 230], [250, 230], [680, 180]];
        let (fan, _, n) = route(&points, &[], true);
        let (push, _, m) = route(&points, &[], false);
        // Three connected origins with two choices each, one isolated point.
        assert_eq!((n, m), (7, 7));
        assert_eq!(distance(fan[0], fan[1]), 90 * 90);
        assert_eq!(distance(push[0], push[1]), 40 * 40);
        let sites = [[220, 100], [385, 100], [550, 100]];
        assert_eq!(route(&sites, &[], true).2, 4);
        assert_eq!(route(&sites, &[], false).2, 3);
    }

    fn reachable(row: &[Point], origin: Point, limit: i32) -> usize {
        row.iter()
            .filter(|&&p| distance(p, origin) <= limit * limit)
            .count()
    }

    #[test]
    fn fan_rewards_distinct_approaches_but_does_not_invent_targets_or_sites() {
        for mirror in [false, true] {
            let turn = |[x, y]: Point| if mirror { [960 - x, y] } else { [x, y] };
            // The old spacing-only pair (400,335) approached the same peak.
            let sites = [[300, 130], [335, 130], [400, 130], [460, 130]].map(turn);
            let peaks = [[360, 166], [455, 166], [360, 212]].map(turn);
            let (fan, _, count) = route(&sites, &peaks, true);
            assert_eq!(count, 12);
            assert_eq!(&fan[..2], &sites[2..]);
            assert_eq!(approaches(&fan, &peaks, true).len(), 2);
            let (focus, _, _) = route(&sites, &peaks, false);
            assert_eq!(approaches(&focus[..2], &peaks, false).len(), 1);
            // No hint for an outlying retry, a distant peak or a duplicate.
            assert!(approaches(&fan, &[], true).is_empty());
            assert!(approaches(&fan, &[turn([300, 340])], true).is_empty());
            let retry = [sites[0], turn([700, 130])];
            assert_eq!(
                approaches(&retry, &[peaks[0], turn([700, 160])], true).len(),
                1
            );
        }
    }

    #[test]
    fn dispersed_opening_uses_the_consumer_radius_not_the_texture_peak() {
        // Three distinct observed sites fit either consumer radius. A near
        // texture peak must not buy an isolated origin instead.
        for (mirror, shift) in [(false, [0, 0]), (true, [0, 0]), (false, [24, 12])] {
            let transform =
                |[x, y]: Point| [if mirror { 960 - x } else { x } + shift[0], y + shift[1]];
            let points = [[240, 230], [545, 230], [590, 230], [635, 230]].map(transform);
            let peaks = [[245, 230]].map(transform);
            for (wide, limit) in [(true, 175), (false, 94)] {
                let (row, _, _) = route(&points, &peaks, wide);
                assert!(row.iter().all(|p| points.contains(p)));
                assert_eq!(
                    reachable(&row, row[0], limit),
                    3,
                    "{wide} {mirror} {shift:?} {row:?}"
                );
                assert!(
                    row.iter().all(|&p| reachable(&row, p, limit) >= 2),
                    "isolated retry {row:?}"
                );
            }
        }
    }

    #[test]
    fn line_uses_observed_positions_and_does_not_inflate_sparse_counts() {
        let points = [
            [300, 80],
            [472, 80],
            [644, 80],
            [334, 80],
            [610, 80],
            [368, 80],
            [576, 80],
        ];
        for n in [1, 2, 3, 5, 7] {
            let sites = &points[..n];
            for (wide, limit, cap) in [(true, 175, 7), (false, 94, 3)] {
                let best = sites
                    .iter()
                    .map(|&p| reachable(sites, p, limit))
                    .max()
                    .unwrap()
                    .min(cap);
                let (row, _, _) = route(sites, &[], wide);
                assert!(row.len() <= 7 && row.iter().all(|p| sites.contains(p)));
                assert!(row.iter().enumerate().all(|(i, p)| !row[..i].contains(p)));
                assert_eq!(
                    reachable(&row, row[0], limit),
                    best,
                    "n={n} wide={wide} {row:?}"
                );
            }
        }
        assert_eq!(route(&[], &[], true), (vec![], vec![], 0));
        let (dedup, _, n) = route(&[[300, 80], [300, 80], [340, 80]], &[], true);
        assert_eq!(n, 2);
        assert_eq!(dedup.len(), 2);
        let isolated = [[200, 80], [480, 80], [760, 80]];
        for wide in [false, true] {
            let (row, _, _) = route(&isolated, &[], wide);
            assert_eq!(reachable(&row, row[0], if wide { 175 } else { 94 }), 1);
            assert!(row.len() >= 2); // a separate observed retry is still useful
        }
    }

    #[test]
    fn measured_textured_field_preserves_an_actual_opening() {
        let source = Source {
            w: 960,
            h: 540,
            seq: 1,
            epoch: 1,
            stamp: 1,
            age: 0,
        };
        for mirror in [false, true] {
            let mut px = vec![0; 960 * 540 * 4];
            for y in 0i32..540 {
                for x in 0i32..960 {
                    let u = if mirror { 959 - x } else { x };
                    let d = 3 * (u - 480).abs() + 4 * (y - 235).abs();
                    let color = if (d - 670).abs() < 5 {
                        [70, 72, 153]
                    } else if (d > 686 && u < 540 && (u - 220).pow(2) + (y - 235).pow(2) > 18 * 18)
                        || (d < 640 && u < 385 && (y - 235).abs() < 60)
                    {
                        [if (u / 3 + y / 3) % 2 == 0 { 10 } else { 235 }; 3]
                    } else {
                        [100; 3]
                    };
                    let i = (y as usize * 960 + x as usize) * 4;
                    px[i..i + 3].copy_from_slice(&color);
                }
            }
            let ((sites, rim, _, _), ground) = boundary::scan(&px, &mut [0; 16]);
            let (kind, all) = entry_points(&ground, &sites, &rim);
            assert_eq!(kind, 0);
            assert!(all.len() >= 3);
            for (variant, limit, cap) in [(1, 175, 7), (2, 94, 3)] {
                let (_, front) = read(source, &px, 8, variant);
                let row = &front.row;
                let best = all
                    .iter()
                    .map(|&p| reachable(&all, p, limit))
                    .max()
                    .unwrap()
                    .min(cap);
                assert_eq!(
                    reachable(row, row[0], limit),
                    best,
                    "mirror={mirror} variant={variant} all={} row={row:?}",
                    all.len()
                );
                assert!(row.iter().all(|p| all.contains(p)));
                assert!(row.iter().all(|&[x, y]| {
                    let u = if mirror { 959 - x } else { x };
                    3 * u.abs_diff(480) + 4 * y.abs_diff(235) >= 670 + 5 * 18
                }));
                eprintln!("measured={} variant={variant} mirror={mirror} selected={} eligible={} min-origin={}", all.len(), row.len(), reachable(row,row[0],limit), row.iter().map(|&p| reachable(row,p,limit)).min().unwrap());
            }
        }
    }

    #[test]
    fn projected_stays_outside_short_outer_ledges_on_both_sides() {
        let px = vec![0; 960 * 540 * 4];
        let mut rim: Vec<_> = (0..9u16)
            .map(|i| [84 + i * 4, 350 - i * 5, 610 + i * 5])
            .collect();
        // A short extension falls below the five-row support threshold.
        // It must still move the deployment line, including on the mirror.
        rim.push([124, 286, 674]);
        let row = projected(&terrain(&px), &rim);
        assert!(row.iter().any(|p| p[0] < 480));
        assert!(row.iter().any(|p| p[0] > 480));
        for [x, y] in row {
            let depth = 3 * x.abs_diff(480) + 4 * y.abs_diff(240);
            assert!(depth >= 3 * (480 - 286) + 4 * (240 - 124) + 5 * 18);
        }
    }

    #[test]
    fn projected_requires_local_contiguous_support() {
        let mut px = vec![0; 960 * 540 * 4];
        let disconnected = [
            [84, 350, 600],
            [108, 318, 600],
            [132, 286, 600],
            [156, 254, 600],
            [180, 222, 600],
        ];
        assert_eq!(entry_points(&terrain(&px), &[], &disconnected), (2, vec![]));
        let mut connected: Vec<_> = (0..5u16)
            .map(|i| [84 + i * 4, 350 - i * 5, 610 + i * 5])
            .collect();
        connected.push([180, 222, 738]); // same line, but not part of its run
        for rim in [
            connected.clone(),
            connected
                .iter()
                .map(|&[y, l, r]| [y, 960 - r, 960 - l])
                .collect(),
        ] {
            let out = projected(&terrain(&px), &rim);
            assert!(!out.is_empty());
            assert!(out.iter().all(|p| p[1] < 180));
        }
        // A disconnected outer witness may not lend authority to a
        // connected but shallower inner court of the same side family.
        let mut nested = disconnected.to_vec();
        nested.extend((0..5u16).map(|i| [188 + i * 4, 292 - i * 5, 600]));
        nested.sort_unstable_by_key(|r| r[0]);
        assert!(projected(&terrain(&px), &nested).iter().all(|p| p[0] > 480));
        // Independent source image: three disconnected red strokes, then
        // connect exactly the same synthetic sides as positive control.
        for broken in [true, false] {
            px.fill(0);
            for y in 76i32..164 {
                if broken
                    && !(76..92).contains(&y)
                    && !(112..128).contains(&y)
                    && !(148..164).contains(&y)
                {
                    continue;
                }
                let x = 350 - (4 * (y - 84)).div_euclid(3);
                for center in [x, 960 - x] {
                    for u in center - 1..=center + 1 {
                        let i = (y as usize * 960 + u as usize) * 4;
                        px[i..i + 3].copy_from_slice(&[10, 70, 200]);
                    }
                }
            }
            let ((sites, rim, _, _), ground) = boundary::scan(&px, &mut [0; 16]);
            assert!(sites.is_empty() && !rim.is_empty());
            let (kind, all) = entry_points(&ground, &sites, &rim);
            assert_eq!(kind, if broken { 2 } else { 1 }, "rim={rim:?} all={all:?}");
        }
    }

    #[test]
    fn target_texture_requires_an_observed_outline() {
        let mut px = vec![0; 960 * 540 * 4];
        for y in 209..225 {
            for x in 398..414 {
                if x % 6 >= 3 {
                    px[(y * 960 + x) * 4..(y * 960 + x) * 4 + 3].fill(255);
                }
            }
        }
        assert!(targets(&px, &[]).is_empty());
        assert_eq!(targets(&px, &[[216, 380, 430]]), vec![[405, 216]]);
    }
}

#[cfg(test)]
#[test]
fn projection_keeps_a_clear_disk_around_short_red_fragments() {
    let mut px = vec![0; 960 * 540 * 4];
    for y in 76i32..164 {
        let x = 350 - (4 * (y - 84)).div_euclid(3);
        for center in [x, 960 - x] {
            for u in center - 1..=center + 1 {
                let i = (y as usize * 960 + u as usize) * 4;
                px[i..i + 3].copy_from_slice(&[10, 70, 200]);
            }
        }
    }
    let ((sites, rim, _, _), ground) = boundary::scan(&px, &mut [0; 16]);
    assert!(sites.is_empty() && !rim.is_empty());
    let clean = projected(&ground, &rim);
    assert!(!clean.is_empty());
    eprintln!("clean projected: {}", clean.len());
    for [x, y] in [[735u16, 144u16], [225, 144]] {
        let mut changed = px.clone();
        for u in x - 4..=x + 4 {
            let i = (usize::from(y) * 960 + usize::from(u)) * 4;
            changed[i..i + 3].copy_from_slice(&[10, 70, 200]);
        }
        let ((measured, observed, _, _), updated) = boundary::scan(&changed, &mut [0; 16]);
        assert!(measured.is_empty());
        assert_eq!(observed, rim); // short obstacle is not an isometric side
        let proposals = projected(&updated, &observed);
        assert!(!proposals.is_empty());
        eprintln!("short fragment [{x},{y}], remaining={} ", proposals.len());
        for p in &proposals {
            let dx = i32::from(p[0].abs_diff(x).saturating_sub(4));
            let dy = i32::from(p[1].abs_diff(y));
            assert!(
                dx * dx + dy * dy > 225,
                "candidate intersects red fragment: {p:?}, [{x},{y}]"
            );
        }
    }
}

#[cfg(test)]
#[test]
fn projection_clearance_is_a_local_chroma_veto_not_a_color_mask() {
    let mut px = vec![0; 960 * 540 * 4];
    for p in px.chunks_exact_mut(4) {
        p[..3].copy_from_slice(&[10, 70, 200]);
    }
    assert!(terrain(&px).clear(480, 240)); // uniformly tinted floor
    for p in px.chunks_exact_mut(4) {
        p[..3].fill(0);
    }
    px[(240 * 960 + 480) * 4..(240 * 960 + 480) * 4 + 3].fill(255);
    assert!(terrain(&px).clear(480, 240)); // achromatic highlight
    px[(240 * 960 + 495) * 4..(240 * 960 + 495) * 4 + 3].copy_from_slice(&[10, 70, 200]);
    let ground = terrain(&px);
    assert!(!ground.clear(480, 240)); // exact disk boundary included
    assert!(ground.clear(479, 240)); // outside disk, no broad veto

    // A disk at the last accepted center extends one row below the mask.
    let at = (435 * 960 + 480) * 4;
    px[at..at + 3].copy_from_slice(&[10, 70, 200]);
    let bottom = terrain(&px);
    assert!(!bottom.clear(480, 420));
    assert!(bottom.clear(480, 419));
    assert!(bottom.clear(481, 420));
}
