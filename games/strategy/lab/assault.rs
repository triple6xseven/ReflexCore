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

// Preserve the actual center of each observed cell, including the two
// short margins at the ends. A missed separator only affects that cell.
fn slots(bar: Option<&strategy::ruler::Ruler>, stock: u16) -> (bool, Vec<[usize; 2]>) {
    let pitch = bar.map_or(0, |r| (usize::from(r.step_tenths) + 5) / 10);
    let rails = bar.map_or(&[][..], |r| r.rails.as_slice());
    let wide = stock == 8 || stock != 17 && (!(30..=50).contains(&pitch) || rails.len() < 7);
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

// The standard sensor already checks red clearance and the outer half-plane.
// Where a narrow or textured strip fails its floor test, fit the *visible*
// isometric sides. A partial inner court or a bare screen corner is not a side.
fn projected(px: &[u8], rim: &[[u16; 3]]) -> Vec<Point> {
    let mut ranked = Vec::new();
    for (column, sign) in [(1, -1i32), (2, 1)] {
        for slope in [-1, 1] {
            let depth = |r: &[u16; 3]| {
                sign * 3 * (i32::from(r[column]) - 480) + slope * 4 * (i32::from(r[0]) - 240)
            };
            // Only admit support values seen along a run. One outlier cannot
            // turn an inner building into an approach or erase the entire side.
            let side: Vec<_> = rim.iter().filter(|r| depth(r) >= 680).collect();
            let Some(support) = side
                .iter()
                .map(|r| depth(r))
                .filter(|&d| side.iter().filter(|r| (depth(r) - d).abs() <= 19).count() >= 5)
                .max()
            else {
                continue;
            };
            for r in side {
                if (depth(r) - support).abs() > 36 {
                    continue;
                }
                let y = usize::from(r[0]);
                if !(60..=420).contains(&y) {
                    continue;
                }
                for advance in [15, 21, 28, 36, 44] {
                    let x = i32::from(r[column]) + sign * advance;
                    if !(196..=764).contains(&x) || depth(r) + 3 * advance < support + 36 {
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
                    if smooth >= 29 && middle >= 6 {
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

fn entry_points(px: &[u8], sites: &[strategy::Site], perimeter: &[[u16; 3]]) -> (u8, Vec<Point>) {
    let points: Vec<_> = sites
        .iter()
        .filter(|s| (195..=765).contains(&s[0]) && (58..=422).contains(&s[1]))
        .map(|s| [s[0], s[1]])
        .collect();
    if !points.is_empty() {
        return (0, points);
    }
    let points = projected(px, perimeter);
    (if points.is_empty() { 2 } else { 1 }, points)
}

fn route(points: &[Point], peaks: &[Point], wide: bool) -> (Vec<Point>, Vec<Point>) {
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
    let center = *points.iter().max_by_key(|&&p| quality(p)).unwrap();
    let mut row = vec![center];
    let span = if wide { 215 } else { 108 };
    while row.len() < if wide { 7 } else { 3 } {
        let next = points
            .iter()
            .filter(|&&q| distance(q, center) <= span * span && !row.contains(&q))
            .max_by_key(|&&q| row.iter().map(|&p| distance(p, q)).min().unwrap());
        if let Some(&next) = next {
            row.push(next)
        } else {
            break;
        }
    }
    // Keep an alternate approach for the pocket check on an unspent stack.
    if row.len() < 7 {
        if let Some(&p) = points
            .iter()
            .filter(|p| !row.contains(p))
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
    (row, aims)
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

pub(super) fn read(source: Source, px: &[u8], stock: u16, variant: u8) -> (String, Front) {
    let start = Instant::now();
    let mut edge = [0; 16];
    let (sites, perimeter, _, _) = boundary::entries(px, &mut edge);
    let (mut kind, points) = entry_points(px, &sites, &perimeter);
    let measured = kind == 0;
    let peaks = targets(px, &perimeter);
    let (mut row, aim) = if points.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        route(&points, &peaks, variant == 1)
    };
    // A single measured point can sit on an unplayable strip of scenery.
    // Keep it first. Offer a few alternatives only along supported sides.
    if measured && row.len() < 3 {
        let options = projected(px, &perimeter);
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
        r#"{{"seq":{seq},"known":{known},"wide":{wide},"measured":{measured},"cards":{cards:?},"row":{row:?},"aim":{aim:?},"edge":{kind},"us":{us},"map":{map:?}}}"#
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

#[test]
fn retry_points_stay_beyond_a_supported_rim_and_avoid_textured_buildings() {
    let mut px = vec![0u8; 960 * 540 * 4];
    let rim: Vec<_> = (0..20u16)
        .map(|i| [90 + 3 * i, 302 - 4 * i, 658 + 4 * i])
        .collect();
    let (kind, all) = entry_points(&px, &[], &rim);
    assert_eq!(kind, 1);
    assert!(all.len() >= 4);
    for wide in [true, false] {
        let (row, _) = route(&all, &[], wide);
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
    let right = projected(&px, &rim);
    assert!(!right.is_empty() && right.iter().all(|p| p[0] > 480));
    for r in [&rim[..4], &[], &[[230, 268, 702]][..]] {
        assert_eq!(entry_points(&px, &[], r), (2, vec![]));
    }
    let good = [[211, 108, 243, 108, 98, 20]];
    assert_eq!(entry_points(&px, &good, &rim), (0, vec![[211, 108]]));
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
        let (row, _) = route(&points, &[[x, 224], [x, 186]], true);
        assert_eq!(row[0][0] < 480, x < 480);
    }
}
