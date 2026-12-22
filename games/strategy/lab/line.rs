//! A bounded opening for one confirmed air roster. Landing sites come
//! directly from three field scans. Texture peaks can affect spacing, never
//! admit a point. They are hypotheses, not classified buildings.
use super::{adjacent, strategy::Site, Entry};

pub(super) const STOCK: u16 = 17;

#[derive(Default)]
pub(super) struct Opening {
    pub drops: Vec<[u16; 2]>,
    pub points: usize,
    pub targets: usize,
    pub ends: Option<[[u16; 2]; 2]>,
}

fn dist(a: &Site, b: &Site) -> i32 {
    let x = i32::from(a[0].abs_diff(b[0]));
    let y = i32::from(a[1].abs_diff(b[1]));
    9 * x * x + 16 * y * y
}

pub(super) fn valid(p: &Site, prior: &[Site]) -> bool {
    (195..=765).contains(&p[0])
        && (58..=422).contains(&p[1])
        && p[4] >= 95
        && p[5] >= 15
        && prior.iter().any(|q| adjacent(q, p))
}

#[derive(Clone, Copy)]
struct Spot {
    site: Site,
    target: Option<usize>,
    travel: i32,
}

// Project onto either slope of the isometric edge. Compare both sides of
// each slope and prefer short approaches to distinct peaks. Never connect
// two opposite sides, interpolate missing ground or extrapolate a corner.
fn spread(candidates: &[Spot], limit: usize) -> Option<Vec<Spot>> {
    let mut best = Vec::new();
    let mut score = i32::MIN;
    for (a, b) in [(3, 4), (3, -4), (-3, 4), (-3, -4)] {
        let normal = |p: Site| a * i32::from(p[0]) + b * i32::from(p[1]);
        let along = |p: Site| a * i32::from(p[0]) - b * i32::from(p[1]);
        let mut edge: Vec<_> = candidates
            .iter()
            .copied()
            .filter(|s| {
                let p = s.site;
                normal(p) - a * i32::from(p[2]) - b * i32::from(p[3]) >= 100
            })
            .collect();
        edge.sort_by_key(|s| (along(s.site), s.site));
        for start in 0..edge.len() {
            let mut row = vec![edge[start]];
            let mut lo = normal(row[0].site);
            let mut hi = lo;
            let mut targets = usize::from(row[0].target.is_some());
            for &next in &edge[start + 1..] {
                let span = along(next.site) - along(row[0].site);
                if span > 1100 || row.len() == limit {
                    break;
                }
                let n = normal(next.site);
                if n.max(hi) - n.min(lo) > 180 {
                    continue;
                }
                let gap = along(next.site) - along(row.last().unwrap().site);
                if gap < 105 {
                    continue;
                }
                if gap > 640 {
                    break;
                }
                lo = lo.min(n);
                hi = hi.max(n);
                if next.target.is_some() && !row.iter().any(|p| p.target == next.target) {
                    targets += 1;
                }
                row.push(next);
                let travel = row.iter().map(|p| p.travel).sum::<i32>() / row.len() as i32;
                // Prefer covering a new likely objective over adding more
                // points with the same first contact. Cap the frontage.
                let value =
                    220 * targets as i32 + 60 * row.len() as i32 + span / 4 - (hi - lo) - travel;
                if value > score {
                    best = row.clone();
                    score = value;
                }
            }
        }
    }
    if best.is_empty() {
        best.push(*candidates.iter().min_by_key(|s| (s.travel, s.site))?);
    }
    Some(best)
}

pub(super) fn plan(
    stock: u16,
    sites: &[Site],
    prior: &[Site],
    older: &[Site],
    grid: [[u32; 3]; 16],
) -> Option<(Vec<Entry>, Opening)> {
    if !matches!(stock, 8 | STOCK) {
        return None;
    }
    let mut peaks = Vec::new();
    for (y, row) in grid.iter().enumerate() {
        let mut mask = row[0];
        while mask != 0 {
            let x = mask.trailing_zeros() as u16;
            peaks.push([112 + x * 25, 52 + y as u16 * 25, 0, 0, 0, 0]);
            mask &= mask - 1;
        }
    }
    let candidates: Vec<_> = sites
        .iter()
        .filter(|p| valid(p, prior) && valid(p, older))
        .map(|&site| {
            let nearest = peaks
                .iter()
                .enumerate()
                .map(|(i, p)| (dist(&site, p), i))
                .min()
                .filter(|&(d, _)| d <= 9 * 180 * 180);
            Spot {
                site,
                target: nearest.map(|(_, i)| i),
                // Bound travel below the value of one additional objective.
                travel: nearest.map_or(190, |(d, _)| d / 1600),
            }
        })
        .collect();
    let row = spread(&candidates, 9.min(usize::from(stock)))?;
    let mid = row.len() / 2;
    let mut anchors = vec![mid];
    for i in [0, row.len() - 1] {
        let p = row[i].site;
        if anchors.iter().all(|&j| {
            let q = row[j].site;
            p[0].abs_diff(q[0]) + p[1].abs_diff(q[1]) >= 60
        }) {
            anchors.push(i);
        }
    }
    let mut routes: Vec<_> = anchors
        .iter()
        .map(|&i| Entry {
            point: row[i].site,
            units: 0,
        })
        .collect();
    let mut visits = [0u16; 9];
    let mut drops = Vec::with_capacity(stock.into());
    let mut targets = 0;
    let mut previous = None;
    // Keep the last unit at the measured center. The escort can follow
    // this exact confirmed landing even if neither flank stays visible.
    for turn in 1..=stock {
        let i = if turn == stock {
            mid
        } else {
            (0..row.len()).min_by_key(|&i| {
                let same =
                    |j: usize| i == j || row[i].target.is_some() && row[j].target == row[i].target;
                let shared: u16 = (0..row.len()).filter(|&j| same(j)).map(|j| visits[j]).sum();
                let repeat = previous.is_some_and(same);
                (
                    if visits[i] == 0 {
                        0
                    } else {
                        (visits[i] + u16::from(i == mid)) * 3 + shared * 2 + u16::from(repeat) * 3
                    },
                    shared,
                    repeat,
                    visits[i],
                    i.abs_diff(mid),
                )
            })?
        };
        visits[i] += 1;
        previous = Some(i);
        let p = row[i].site;
        let lane = anchors
            .iter()
            .enumerate()
            .min_by_key(|(_, j)| dist(&p, &row[**j].site))?
            .0;
        routes[lane].units += 1;
        drops.push([p[0], p[1]]);
    }
    for (i, p) in row.iter().enumerate() {
        if visits[i] > 0
            && p.target.is_some()
            && !(0..i).any(|j| visits[j] > 0 && row[j].target == p.target)
        {
            targets += 1;
        }
    }
    if routes.iter().any(|e| e.units == 0) {
        return None;
    }
    let ends = Some([0, row.len() - 1].map(|i| [row[i].site[0], row[i].site[1]]));
    Some((
        routes,
        Opening {
            drops,
            ends,
            points: visits.iter().filter(|&&v| v > 0).count(),
            targets,
        },
    ))
}

#[test]
fn the_full_line_uses_only_repeated_exterior_sites_and_returns_to_center() {
    let edge = |i: u16| {
        [
            310 + i * 32,
            160 + i * 24,
            346 + i * 32,
            160 + i * 24,
            98,
            19,
        ]
    };
    let mut confirmed: Vec<_> = (0..5).map(edge).collect();
    let mut now = confirmed.clone();
    now.push(edge(5)); // New on this frame.
    for bad in [
        [502, 304, 538, 304, 94, 20],
        [534, 328, 570, 328, 100, 14],
        [780, 360, 816, 360, 100, 20],
    ] {
        confirmed.push(bad);
        now.push(bad);
    }
    let mut grid = [[0; 3]; 16];
    grid[5][0] = 1 << 11;
    grid[8][0] = 1 << 16;
    let (mix, short) = plan(8, &now, &confirmed, &confirmed, grid).unwrap();
    assert_eq!(short.drops.len(), 8);
    assert_eq!(mix.iter().map(|e| e.units).sum::<u16>(), 8);
    assert_eq!(short.drops.last().unwrap(), &edge(2)[..2]);
    assert!(plan(7, &now, &confirmed, &confirmed, grid).is_none());
    let (routes, result) = plan(STOCK, &now, &confirmed, &confirmed, grid).unwrap();
    assert_eq!(
        (result.drops.len(), result.points, result.targets),
        (17, 5, 2)
    );
    assert_eq!(routes.len(), 3);
    assert_eq!(routes.iter().map(|e| e.units).sum::<u16>(), 17);
    assert_eq!(result.drops.last().unwrap(), &edge(2)[..2]);
    assert!(result
        .drops
        .iter()
        .all(|p| confirmed[..5].iter().any(|s| p == &s[..2])));
    let on_right = result.drops.iter().filter(|p| p[0] >= 406).count();
    assert!((6..=10).contains(&on_right));
    assert!(result.drops[..5]
        .iter()
        .enumerate()
        .all(|(i, p)| !result.drops[..i].contains(p)));
}

#[test]
fn no_line_between_two_opposing_edges() {
    let p = [232, 200, 268, 200, 98, 19];
    let far = [744, 200, 708, 200, 98, 19];
    let sites = [p, far];
    let (r, o) = plan(STOCK, &sites, &sites, &sites, [[0; 3]; 16]).unwrap();
    assert!(plan(STOCK, &sites, &sites, &[], [[0; 3]; 16]).is_none());
    assert!(plan(STOCK, &sites, &[p], &[far], [[0; 3]; 16]).is_none());
    assert_eq!(o.drops, vec![[232, 200]; 17]);
    assert_eq!(r[0].units, 17);
}
