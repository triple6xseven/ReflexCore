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
    let n = if wide { 15 } else { 14 };
    let start = (960 - n * step.min(nominal + 1)) / 2;
    let centers = (0..n)
        .map(|i| {
            let guess = if wide {
                // The siege and hero groups have slightly wider gutters.
                [
                    42, 102, 163, 225, 292, 357, 418, 479, 540, 604, 665, 726, 787, 848, 909,
                ][i]
            } else {
                start + i * step.min(nominal + 1) + step / 2
            };
            let observed = rails
                .windows(2)
                .filter_map(|pair| {
                    let (l, r) = (usize::from(pair[0]), usize::from(pair[1]));
                    let mid = (l + r) / 2;
                    ((r - l).abs_diff(step) <= 7 && mid.abs_diff(guess) <= step / 4).then_some(mid)
                })
                .min_by_key(|mid| mid.abs_diff(guess));
            [observed.unwrap_or(guess).clamp(24, 936), step - 4]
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

// Sample the full edge before dropping to an estimate. A short visible
// corner can fall entirely between two widely spaced horizontal samples.
fn projected(perimeter: &[[u16; 3]]) -> Vec<Point> {
    let mut points = Vec::new();
    for &[y, l, r] in perimeter {
        if !(58..=422).contains(&y) {
            continue;
        }
        for (x, dx) in [(i32::from(l), -1), (i32::from(r), 1)] {
            let Some(x) = [36, 20]
                .map(|d| x + dx * d)
                .into_iter()
                .find(|x| (196..=764).contains(x))
            else {
                continue;
            };
            let p = [x as u16, y];
            if points.iter().all(|&q| distance(q, p) > 24 * 24) {
                points.push(p);
            }
        }
        if points.len() >= 60 {
            break;
        }
    }
    points
}

// The first site is also the siege and support entry. Keep it even when
// the only way to spread the opening is to add a projected shoulder.
fn spread(row: &mut Vec<Point>, perimeter: &[[u16; 3]]) -> bool {
    if row.len() >= 3 || row.is_empty() {
        return false;
    }
    let before = row.len();
    let center = row[0];
    let candidates = projected(perimeter);
    while row.len() < 3 {
        let span = |q| row.iter().map(|&p| distance(p, q)).min().unwrap();
        let best = candidates
            .iter()
            .copied()
            .filter(|&p| distance(p, center) <= 108 * 108 && span(p) >= 16 * 16)
            .max_by_key(|&p| span(p));
        if let Some(p) = best {
            row.push(p);
        } else {
            break;
        }
    }
    row.len() > before
}

fn entry_points(sites: &[strategy::Site], perimeter: &[[u16; 3]]) -> (u8, Vec<Point>) {
    let points: Vec<_> = sites
        .iter()
        .filter(|s| (195..=765).contains(&s[0]) && (58..=422).contains(&s[1]))
        .map(|s| [s[0], s[1]])
        .collect();
    if !points.is_empty() {
        return (0, points);
    }
    let mut points = projected(perimeter);
    if !points.is_empty() {
        return (1, points);
    }
    // Do not commit the entire wave to a single estimated map scale.
    // Fan out across three depths in each corner, inside the play area.
    for sx in [-1, 1] {
        for sy in [-1, 1] {
            for dx in [200, 240, 276] {
                for dy in [120, 148, 176] {
                    points.push(landing(480 + sx * dx, 240 + sy * dy));
                }
            }
        }
    }
    (2, points)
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

pub(super) fn read(source: Source, px: &[u8], stock: u16, variant: u8) -> String {
    let start = Instant::now();
    let mut edge = [0; 16];
    let (sites, perimeter, _, _) = boundary::entries(px, &mut edge);
    let (mut kind, points) = entry_points(&sites, &perimeter);
    let measured = kind == 0;
    let peaks = targets(px, &perimeter);
    let (mut row, aim) = route(&points, &peaks, variant == 1);
    if kind == 0 && spread(&mut row, &perimeter) {
        kind = 1;
    }
    let (wide, cards) = slots(source.read_bar(px).as_ref(), stock);
    let mut selected = [0; 16];
    let mut possible = [0; 16];
    let mut target = [0; 16];
    for p in &peaks {
        put(&mut target, p[0], p[1]);
    }
    for p in points.iter().chain(&row) {
        put(&mut possible, p[0], p[1]);
    }
    put(&mut selected, row[0][0], row[0][1]);
    let map: [[u32; 5]; 16] =
        std::array::from_fn(|i| [i as u32, edge[i], target[i], possible[i], selected[i]]);
    let us = start.elapsed().as_micros().max(1);
    let seq = source.seq;
    format!(
        r#"{{"seq":{seq},"wide":{wide},"measured":{measured},"cards":{cards:?},"row":{row:?},"aim":{aim:?},"edge":{kind},"us":{us},"map":{map:?}}}"#
    )
}

#[test]
fn no_floor_can_use_a_visible_edge_or_mark_a_fully_estimated_front() {
    let (kind, p) = entry_points(&[], &[[230, 268, 702]]);
    assert_eq!((kind, p), (1, vec![[232, 230], [738, 230]]));
    let (kind, p) = entry_points(&[], &[]);
    assert_eq!(kind, 2);
    for wide in [false, true] {
        let (row, aim) = route(&p, &[], wide);
        assert!(row.len() >= 2 && aim.len() == 5);
        assert!(row
            .iter()
            .chain(&aim)
            .all(|p| (195..=765).contains(&p[0]) && (58..=422).contains(&p[1])));
    }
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
fn narrow_corner_keeps_the_main_entry_and_marks_the_extra_points() {
    let site = [205, 66];
    let mut row = vec![site];
    let edge = [
        [40, 281, 671],
        [60, 274, 693],
        [80, 226, 727],
        [99, 186, 814],
    ];
    assert!(spread(&mut row, &edge));
    assert_eq!(row[0], site);
    assert_eq!(row.len(), 3);
    assert!(row[1..]
        .iter()
        .all(|&p| p[0] < 270 && distance(p, site) >= 16 * 16));
    let before = row.clone();
    assert!(!spread(&mut row, &edge));
    assert_eq!(row, before);
    assert!(!spread(&mut vec![site], &[[44, 146, 788]]));
    assert_eq!(
        entry_points(&[], &[[42, 155, 790], [68, 218, 807]]),
        (1, vec![[198, 68]])
    );
}

#[test]
fn blind_line_does_not_depend_on_one_map_scale() {
    let (_, points) = entry_points(&[], &[]);
    let depth = |[x, y]: Point| (3 * x.abs_diff(480)) / 4 + y.abs_diff(240);
    for broad in [false, true] {
        let (row, _) = route(&points, &[], broad);
        let mut offsets = row.iter().copied().map(depth).collect::<Vec<_>>();
        offsets.sort_unstable();
        assert!(offsets.len() >= 3 && offsets[0] >= 270);
        assert!(offsets.last().unwrap() - offsets[0] >= 45);
    }
}

#[test]
fn a_new_dense_target_group_changes_the_entry() {
    let points = [[200, 230], [760, 220], [265, 140], [700, 130]];
    for x in [210, 750] {
        let (row, _) = route(&points, &[[x, 224], [x, 186]], true);
        assert_eq!(row[0][0] < 480, x < 480);
    }
}
