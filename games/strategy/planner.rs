use super::{dist, same_site, site_xy, Blob, Point, Site, W};
use std::time::{Duration, Instant};
// The proposal describes spatial coverage under two travel hypotheses. Neither
// hypothesis supplies observed troop types, damage, pathability or permission.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub(super) struct Plan {
    pub(super) cost: u32,
    uncovered: u8,
    longest: u16,
    pub(super) count: usize,
    pub(super) at: [usize; 3],
    pub(super) shares: [u8; 3],
    pub(super) reserve: u8,
}
#[derive(Debug, Default)]
pub(super) struct Routes {
    pub(super) selected: Option<Plan>,
    pub(super) reason: Reason,
    pub(super) greedy: Option<Plan>,
    pub(super) best: Option<Plan>,
    pub(super) alternatives: Vec<Plan>,
    pub(super) shortlist: Vec<Plan>,
    pub(super) sectors: usize,
    pub(super) nodes: u16,
    pub(super) limited: bool,
}
fn zone(a: Point, center: Point) -> u8 {
    let dx = i32::from(a[0]) - i32::from(center[0]);
    let dy = (i32::from(a[1]) - i32::from(center[1])) * 4 / 3;
    if dx.abs() > dy.abs() * 2 {
        return if dx > 0 { 0 } else { 4 };
    }
    if dy.abs() > dx.abs() * 2 {
        return if dy > 0 { 2 } else { 6 };
    }
    match (dx > 0, dy > 0) {
        (true, true) => 1,
        (false, true) => 3,
        (false, false) => 5,
        _ => 7,
    }
}
pub(super) fn friction(from: Point, to: Point, c: &[u32]) -> u32 {
    // Exclude the destination itself. An unobserved cell increases uncertainty.
    let mut extra = 0;
    for k in 1..13 {
        let cell = |i: usize| (usize::from(from[i]) * (14 - k) + usize::from(to[i]) * k) / 140;
        let v = c[cell(1) * W + cell(0)];
        let [flat, edges, _red, contrast] = v.to_le_bytes();
        extra += if v == 0 {
            16
        } else if contrast > 32 && flat < 30 {
            9
        } else if edges > 46 {
            6
        } else {
            0
        };
    }
    extra
}
pub(super) fn sectors(points: &[Blob], sites: &[Site]) -> Vec<u8> {
    let center = std::array::from_fn(|i| {
        (points.iter().map(|b| usize::from(b.at[i])).sum::<usize>() / points.len()) as u16
    });
    sites.iter().map(|s| zone(site_xy(s), center)).collect()
}
const LIMIT: u16 = 2048;
const WIDTH: usize = 9;
pub(super) fn rank(
    points: &[Blob],
    sites: &[Site],
    cells: &[u32],
    started: Instant,
    budget: Duration,
    previous: Option<&Choice>,
) -> Routes {
    let mut result = Routes::default();
    let sectors = sectors(points, sites);
    result.sectors = sectors
        .iter()
        .fold(0u8, |mask, &i| mask | (1 << i))
        .count_ones() as usize;
    let mut costs = Vec::with_capacity(sites.len());
    for site in sites {
        if started.elapsed() >= budget {
            result.limited = true;
            return result;
        }
        let entry = site_xy(site);
        let pad = u32::from((100 - site[4]) * 4 + (20 - site[5]) * 2);
        costs.push(
            points
                .iter()
                .map(|p| {
                    let base = dist(entry, p.at) + pad;
                    [
                        base,
                        base + base / 5
                            + friction(entry, p.at, cells)
                            + (200 - u32::from(p.strength.min(200))) / 6,
                    ]
                })
                .collect::<Vec<_>>(),
        );
    }
    let evaluate = |chosen: [usize; 3], n: usize, shares: [u8; 3]| {
        let mut demand = [0u32; 3];
        let mut sum = 0;
        let mut max = 0;
        let mut far = 0;
        let mut uncertainty = 0;
        for i in 0..points.len() {
            let mut travel = [u32::MAX; 2];
            let mut owner = 0;
            for k in 0..n {
                let [low, high] = costs[chosen[k]][i];
                let delay = k as u32 * 12;
                travel[0] = travel[0].min(low + delay);
                if high + delay < travel[1] {
                    travel[1] = high + delay;
                    owner = k;
                }
            }
            demand[owner] += 1;
            uncertainty += travel[1] - travel[0];
            far += u8::from(travel[1] > 540);
            sum += travel[1] * 3 + travel[0];
            max = max.max(travel[1]);
        }
        let count = points.len() as u32;
        let reserve = 100 - shares.iter().sum::<u8>();
        let mut balance = 0;
        for j in 0..n {
            balance += (100 * demand[j] / count).saturating_sub(shares[j] as u32);
        }
        let caution = (uncertainty / count / 8).min(24);
        let cost = sum / count
            + max * 2
            + u32::from(far) * 1100 / count
            + n as u32 * 114
            + balance * 7
            + u32::from(reserve).abs_diff(caution) * 5;
        Plan {
            cost,
            uncovered: far,
            longest: max as u16,
            count: n,
            at: chosen,
            shares,
            reserve,
        }
    };
    let incumbent = previous.and_then(|p| {
        p.bind(sites, &sectors)
            .map(|indices| evaluate(indices, p.sites.len(), p.shares))
    });
    let mut frontier = vec![[usize::MAX; 3]];
    let shares: [&[[u8; 3]]; 3] = [
        &[[90, 0, 0], [80, 0, 0]],
        &[[45, 45, 0], [60, 30, 0], [50, 30, 0], [40, 40, 0]],
        &[[30, 30, 30], [45, 25, 20], [40, 20, 20], [30, 25, 25]],
    ];
    let mut winners = Vec::new();
    'levels: for depth in 0..3 {
        let mut nodes = vec![];
        for prefix in frontier {
            for j in 0..sites.len() {
                if prefix[..depth].iter().any(|&k| {
                    sectors[k] == sectors[j] || dist(site_xy(&sites[k]), site_xy(&sites[j])) < 94
                }) {
                    continue;
                }
                let mut at = prefix;
                at[depth] = j;
                let mut winner = None;
                for &split in shares[depth] {
                    if result.nodes >= LIMIT || started.elapsed() >= budget {
                        result.limited = true;
                        break 'levels;
                    }
                    let plan = evaluate(at, depth + 1, split);
                    result.nodes += 1;
                    if depth == 0 && result.greedy.is_none_or(|x| plan < x) {
                        result.greedy = Some(plan);
                    }
                    if result.best.is_none_or(|x| plan < x) {
                        result.best = Some(plan);
                    }
                    if winner.is_none_or(|x| plan < x) {
                        winner = Some(plan);
                    }
                }
                if let Some(p) = winner {
                    nodes.push(p);
                }
            }
        }
        if nodes.is_empty() {
            break;
        }
        nodes.sort_unstable();
        let mut seen = Vec::new();
        frontier = Vec::new();
        for p in &nodes {
            let key = p.at[..p.count]
                .iter()
                .fold(0u8, |a, &i| a | (1u8 << sectors[i]));
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            frontier.push(p.at);
            // Give each feasible group count a chance in the forward pass.
            // Static cost alone can discard all the longer multi-stage routes.
            if frontier.len() <= 3 {
                result.shortlist.push(*p);
            }
            winners.push(*p);
            if frontier.len() == WIDTH {
                break;
            }
        }
        // Keep alternative entry geometry even if a single sector dominates.
        if frontier.len() < WIDTH {
            for p in nodes {
                if !frontier.contains(&p.at) {
                    if frontier.len() < 3 {
                        result.shortlist.push(p);
                    }
                    frontier.push(p.at);
                }
                if frontier.len() == WIDTH {
                    break;
                }
            }
        }
    }
    (result.selected, result.reason) = retain(incumbent, result.best);
    if let Some(best) = result.best {
        winners.push(best);
        winners.sort_unstable();
        winners.dedup();
        winners.truncate(5);
        result.alternatives = winners;
    }
    result
}
// Remember a distribution only as a hypothesis. Each entry must bind again
// to one and only one current high-resolution proposal, including its boundary.
#[derive(Clone, Debug)]
pub(super) struct Choice {
    sites: Vec<Site>,
    shares: [u8; 3],
}
impl Choice {
    pub(super) fn new(p: Plan, s: &[Site]) -> Self {
        Self {
            sites: p.at[..p.count].iter().map(|&i| s[i]).collect(),
            shares: p.shares,
        }
    }
    pub(super) fn rebind(&self, points: &[Blob], sites: &[Site]) -> Option<Plan> {
        let sectors = sectors(points, sites);
        let at = self.bind(sites, &sectors)?;
        Some(Plan {
            at,
            count: self.sites.len(),
            shares: self.shares,
            reserve: 100 - self.shares.iter().sum::<u8>(),
            // Static metrics are not carried between observations.
            cost: u32::MAX,
            uncovered: u8::MAX,
            longest: u16::MAX,
        })
    }
    fn bind(&self, sites: &[Site], sectors: &[u8]) -> Option<[usize; 3]> {
        let mut found = [usize::MAX; 3];
        for (i, s) in self.sites.iter().enumerate() {
            let mut candidates = sites
                .iter()
                .enumerate()
                .filter(|(_, new)| same_site(s, new));
            let (j, site) = candidates.next()?;
            if candidates.next().is_some()
                || found[..i].iter().any(|&a| {
                    a == j
                        || sectors[a] == sectors[j]
                        || dist(site_xy(&sites[a]), site_xy(site)) < 94
                })
            {
                return None;
            }
            found[i] = j;
        }
        Some(found)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Reason {
    #[default]
    NoChoice = 0,
    New = 1,
    Stable = 2,
    Margin = 3,
    Changed = 4,
    Fallback = 5,
}
fn retain(incumbent: Option<Plan>, challenger: Option<Plan>) -> (Option<Plan>, Reason) {
    match (incumbent, challenger) {
        (None, None) => (None, Reason::NoChoice),
        (None, Some(p)) => (Some(p), Reason::New),
        (Some(p), None) => (Some(p), Reason::Fallback),
        (Some(p), Some(q)) if p == q => (Some(q), Reason::Stable),
        (Some(p), Some(q))
            if q.cost * 100 < p.cost * 95
                || q.uncovered.saturating_add(2) < p.uncovered && q.cost < p.cost =>
        {
            (Some(q), Reason::Changed)
        }
        (Some(p), Some(_)) => (Some(p), Reason::Margin),
    }
}
