//! Spatial evidence and hypothetical approaches. No permission or input surface.
//! All positions live for a single capture. Never return an action coordinate.
// The Rust core is consumed directly by the enrolled lab adapter. It owns
// no handles and cannot open files, call a model or dispatch controls.
use std::collections::VecDeque;
use std::time::{Duration, Instant};
pub mod outlook;
#[cfg(test)]
mod palette;
mod planner;
// The standalone reader and library share the same pure selection contract.
#[path = "../../src/replanning.rs"]
pub mod replanning;
mod review;
pub use self::review::Replan;
pub mod ruler;
pub mod sensor;
mod silhouette;
pub mod timeline;
use self::planner::{rank, Choice, Routes};
use self::ruler::Ruler;
#[cfg(test)]
mod tests;
const FRAME_BUDGET: Duration = Duration::from_millis(12);
const W: usize = 96;
const H: usize = 44;
pub const GRID: usize = W * H;
pub type Site = [u16; 6];
type Point = [u16; 2];
#[derive(Clone, Debug)]
pub struct Frame {
    /// Source dimensions. Geometry below uses the adapter's normalized view.
    pub w: u64,
    pub h: u64,
    pub seq: u64,
    pub epoch: u64,
    /// Capture timestamp in monotonic 100 ns units. Start a new observer per window incarnation.
    pub stamp: u64,
    /// Frame age at extraction start and measured extraction cost in microseconds.
    pub age: u64,
    pub cost: u64,
    pub rows: u64,
    pub cols: u64,
    /// [sample x,y, boundary x,y, patch coverage %, clearance] in the normalized 960 x 540 plane.
    pub sites: Vec<Site>,
    /// [y, left, right] at observed 4-pixel intervals. Do not interpolate holes.
    pub edge: Vec<[u16; 3]>,
    /// [left, right, vertical contrast votes] in the inventory strip.
    pub rails: Vec<[u16; 3]>,
    /// 96 x 44 cells. Little-endian counts of flat, textured, red and high-contrast pixels per 10 x 10 block.
    pub cells: Vec<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Invalid,
    Late,
    NoBoundary,
    Changed,
    Observing,
    Partial,
    Estimates,
}
#[derive(Clone, Debug)]
struct Blob {
    at: Point,
    width: u16,
    strength: u16,
}
#[derive(Debug)]
struct View {
    geometry: [u64; 3],
    seq: u64,
    stamp: u64,
    cells: Vec<u32>,
    edge: Vec<[u16; 3]>,
    sites: Vec<Site>,
    blobs: Vec<Blob>,
    bars: Vec<[u16; 3]>,
    solo: Option<[u16; 2]>,
}
struct Anchor {
    cells: Vec<u32>,
    edge: Vec<[u16; 3]>,
}
#[derive(Default)]
pub struct Observer {
    projected: outlook::History,
    current: Option<Choice>,
    previous: VecDeque<View>,
    epoch: u64,
    last: Option<(u64, u64, u64)>,
    origin: Option<Anchor>,
}
#[derive(Debug)]
pub struct Evidence {
    pub phase: Phase,
    pub epoch: u64,
    pub tracked: usize,
    pub sample_rows: usize,
    rim: [u32; 16],
    pub drift: u32,
    pub pitch_tenths: u16,
    pub(crate) bar: Option<Ruler>,
    points: Vec<Blob>,
    sites: Vec<Site>,
    routes: Routes,
}
impl Evidence {
    fn new(phase: Phase, epoch: u64) -> Self {
        Self {
            phase,
            epoch,
            tracked: 0,
            drift: 0,
            sample_rows: 0,
            rim: [0; 16],
            pitch_tenths: 0,
            bar: None,
            points: vec![],
            sites: vec![],
            routes: Routes::default(),
        }
    }

    /// Display only the edge sampled in this view. There are no proposal
    /// dots or inferred deployment permissions before stable tracking.
    pub fn outline(&self) -> Option<[u32; 16]> {
        self.rim.iter().any(|&v| v != 0).then_some(self.rim)
    }

    pub fn estimates(&self) -> usize {
        self.points.len()
    }
    pub fn candidates(&self) -> usize {
        self.sites.len()
    }
    pub fn compared(&self) -> u16 {
        self.routes.nodes
    }
    pub fn capped(&self) -> bool {
        self.routes.limited
    }
    pub fn alternatives(&self) -> usize {
        self.routes.alternatives.len()
    }
    pub fn sectors(&self) -> usize {
        self.routes.sectors
    }
    pub fn costs(&self) -> [Option<u32>; 3] {
        [self.routes.greedy, self.routes.best, self.routes.selected].map(|o| o.map(|p| p.cost))
    }
    pub fn shares(&self) -> [u8; 4] {
        self.routes.selected.map_or([0; 4], |p| {
            [p.shares[0], p.shares[1], p.shares[2], p.reserve]
        })
    }
    /// Same coarse display grid as the practice view. The highlighted entries
    /// must come from this frame's final forecast, not the static shortlist.
    pub fn diagram(&self, selected: &[u32; 16]) -> [[u32; 5]; 16] {
        let mask = self.overlay();
        std::array::from_fn(|i| {
            let [patches, choices, _] = mask[i];
            [
                i as u32,
                self.rim[i],
                patches,
                choices,
                selected[i] & choices,
            ]
        })
    }

    /// Lossy display only. Columns are texture peaks, possible approaches and
    /// the selected subset. Neither site coordinates nor input authority leave this observer.
    pub fn overlay(&self) -> [[u32; 3]; 16] {
        let mut out = [[0; 3]; 16];
        let mut dot = |[x, y]: Point, channel: usize| {
            if (100..850).contains(&x) && (40..440).contains(&y) {
                out[usize::from((y - 40) / 25)][channel] |= 1u32 << ((x - 100) / 25);
            }
        };
        for blob in &self.points {
            dot(blob.at, 0);
        }
        for (i, site) in self.sites.iter().enumerate() {
            dot(site_xy(site), 1);
            if self
                .routes
                .selected
                .is_some_and(|p| p.at[..p.count].contains(&i))
            {
                dot(site_xy(site), 2);
            }
        }
        out
    }
}
fn valid(f: &Frame) -> bool {
    (480..=960).contains(&f.w)
        && (240..=700).contains(&f.h)
        && (f.w * 9).abs_diff(f.h * 16) <= 85
        && f.seq > 0
        && f.stamp > 0
        && f.epoch > 0
        && f.cells.len() == GRID
        && f.rows <= 440
        && f.cols <= 960
        && f.sites.len() <= 64
        && f.edge.len() <= 110
        && f.rails.len() <= 180
        && f.cells
            .iter()
            .all(|v| v.to_le_bytes().iter().all(|n| *n <= 100))
        && f.sites.iter().enumerate().all(|(i, &[x, y, a, b, g, m])| {
            (195..=765).contains(&x)
                && (58..=422).contains(&y)
                && (132..828).contains(&a)
                && (19..441).contains(&b)
                && (95..=100).contains(&g)
                && (15..=20).contains(&m)
                && (x == a || y == b)
                && matches!(x.abs_diff(a) + y.abs_diff(b), 36 | 42 | 49)
                && f.sites[..i].iter().all(|p| dist([x, y], site_xy(p)) >= 24)
        })
        && f.edge.windows(2).all(|p| p[0][0] < p[1][0])
        && f.edge.iter().all(|&[y, l, r]| {
            (27..437).contains(&y) && y % 4 == 0 && (133..828).contains(&l) && r < 828 && l + 80 < r
        })
        && f.rails.windows(2).all(|p| p[0][1] < p[1][0])
        && f.rails
            .iter()
            .all(|&[a, b, h]| a >= 40 && b < 935 && a <= b && (29..=65).contains(&h))
}
fn dist(a: Point, b: Point) -> u32 {
    let dx = i32::from(a[0]) - i32::from(b[0]);
    let dy = i32::from(a[1]) - i32::from(b[1]);
    ((dx * dx + dy * dy * 16 / 9) as f64).sqrt().round() as u32
}
fn site_xy(s: &Site) -> Point {
    [s[0], s[1]]
}
fn same_site(a: &Site, b: &Site) -> bool {
    dist(site_xy(a), site_xy(b)) <= 8
        && dist([a[2], a[3]], [b[2], b[3]]) <= 8
        && a[0].cmp(&a[2]) == b[0].cmp(&b[2])
        && a[1].cmp(&a[3]) == b[1].cmp(&b[3])
}
fn grid_drift(prev: &[u32], now: &[u32]) -> u32 {
    // Fraction of substantially changed active cells, in per mille. Missing cells count.
    let mut total = 0;
    let mut changed = 0;
    for (&a, &b) in prev.iter().zip(now) {
        if a == 0 && b == 0 {
            continue;
        }
        total += 1;
        if a.to_le_bytes()
            .into_iter()
            .zip(b.to_le_bytes())
            .map(|(i, j)| u32::from(i.abs_diff(j)))
            .sum::<u32>()
            >= 46
        {
            changed += 1;
        }
    }
    1000 * changed / total.max(1)
}
fn anchorage(previous: &[[u16; 3]], current: &[[u16; 3]]) -> bool {
    let count = current
        .iter()
        .filter(|&&[y, l, r]| {
            previous
                .iter()
                .any(|&[z, a, b]| y.abs_diff(z) <= 4 && l.abs_diff(a) <= 8 && r.abs_diff(b) <= 8)
        })
        .count();
    count >= 12 && count * 100 >= current.len().max(previous.len()) * 42
}
fn active(cx: usize, cy: usize) -> bool {
    (10..86).contains(&cx)
        && cy >= 2
        && cy < H
        && !(cy < 12 && !(22..74).contains(&cx))
        && !(cy > 34 && !(20..76).contains(&cx))
}
fn features(f: &Frame) -> Vec<Blob> {
    // Window average: a candidate needs texture and non-ground evidence. The
    // envelope clips the search region only, it does not infer a deployable area.
    let mut integral = vec![0u32; (W + 1) * (H + 1)];
    for y in 0..H {
        let mut line = 0;
        for x in 0..W {
            let v = f.cells[y * W + x];
            if v != 0 && active(x, y) {
                let [flat, edge, red, contrast] = v.to_le_bytes().map(u32::from);
                if edge >= 12 && flat < 89 && red < 70 {
                    line += edge.min(72) * 2 + contrast.min(60) + (100 - flat) / 3;
                }
            }
            let idx = (y + 1) * (W + 1) + x + 1;
            integral[idx] = line + integral[idx - W - 1];
        }
    }
    let sum = |x: usize, y: usize, r: usize| {
        let i = (y - r) * (W + 1);
        let j = (y + r + 1) * (W + 1);
        integral[j + x + r + 1] + integral[i + x - r]
            - integral[j + x - r]
            - integral[i + x + r + 1]
    };
    let mut possible = Vec::new();
    for y in 4..H - 4 {
        let center = (y * 10 + 5) as u16;
        let Some(&[_, a, b]) = f
            .edge
            .iter()
            .filter(|p| p[0].abs_diff(center) <= 6)
            .min_by_key(|r| r[0].abs_diff(center))
        else {
            continue;
        };
        for x in 12..W - 12 {
            let col = (x * 10 + 5) as u16;
            if !active(x, y) || col <= a + 13 || col + 13 >= b {
                continue;
            }
            let mut best = None;
            for r in [1usize, 2, 3] {
                let area = (2 * r + 1).pow(2) as u32;
                let inner = sum(x, y, r);
                let mean = inner / area;
                let ring = (sum(x, y, r + 1) - inner) / (8 * (r as u32 + 1));
                if mean < 61 || mean < ring + 9 {
                    continue;
                }
                let score = (mean + (mean - ring) / 2 + (r as u32 - 1) * 6) as u16;
                if best.is_none_or(|(s, _)| score > s) {
                    best = Some((score, (2 * r + 1) as u16 * 10));
                }
            }
            if let Some((strength, width)) = best {
                possible.push(Blob {
                    at: [col, center],
                    width,
                    strength,
                });
            }
        }
    }
    possible.sort_by_key(|c| (std::cmp::Reverse(c.strength), c.at));
    let mut kept: Vec<Blob> = Vec::new();
    for v in possible {
        if kept
            .iter()
            .all(|p| dist(v.at, p.at) >= u32::from((v.width + p.width) * 5 / 12))
        {
            kept.push(v);
            if kept.len() == 80 {
                break;
            }
        }
    }
    kept
}
fn repeated_bar(b: &[u16; 3], v: &View) -> bool {
    v.bars
        .iter()
        .any(|a| a[0].abs_diff(b[0]) < 3 && a[1].abs_diff(b[1]) < 3)
}
impl Observer {
    fn reset(&mut self, cause: Phase) -> Evidence {
        if !self.previous.is_empty() {
            self.epoch = self.epoch.saturating_add(1);
        }
        self.previous.clear();
        self.origin = None;
        self.current = None;
        self.projected = Default::default();
        Evidence::new(cause, self.epoch)
    }
    // A caller can compare the baseline and forward estimates without changing
    // the original wire format. Discard both on expiry, including CPU time
    // spent rechecking the shortlist.
    #[cfg(test)]
    pub fn assess(&mut self, f: &Frame, budget: Duration) -> (Evidence, Option<outlook::Outlook>) {
        self.assess_with(f, budget, |_| None)
    }

    #[cfg(test)]
    fn assess_with(
        &mut self,
        f: &Frame,
        budget: Duration,
        capacity: impl FnOnce(&Evidence) -> Option<u16>,
    ) -> (Evidence, Option<outlook::Outlook>) {
        self.assess_inventory(f, budget, None, capacity)
    }

    fn assess_inventory(
        &mut self,
        f: &Frame,
        budget: Duration,
        solo: Option<[u16; 2]>,
        capacity: impl FnOnce(&Evidence) -> Option<u16>,
    ) -> (Evidence, Option<outlook::Outlook>) {
        let start = Instant::now();
        // The sensor supplies FRAME_BUDGET. Observation and projection share
        // that deadline even when an offline fixture supplies a longer budget.
        let evidence = self.observe(f, budget, solo);
        // A count is eligible only inside a measured interval of this frame.
        let stock = capacity(&evidence);
        if evidence.phase != Phase::Estimates {
            self.projected = Default::default();
            return (evidence, None);
        }
        let estimate = evidence.project(
            &f.cells,
            start,
            budget,
            &self.projected,
            stock,
            outlook::Timing::Live,
        );
        if f.age
            .saturating_add(f.cost)
            .saturating_add(start.elapsed().as_micros() as u64)
            > 500_000
        {
            return (self.reset(Phase::Late), None);
        }
        if let Some((outcome, proposal)) = &estimate {
            self.projected
                .record(f.seq, proposal, &evidence.sites, outcome);
        } else {
            self.projected = Default::default();
        }
        (evidence, estimate.map(|(o, _)| o))
    }

    pub fn update(&mut self, f: &Frame, budget: Duration) -> Evidence {
        self.projected = Default::default();
        self.observe(f, budget, None)
    }

    fn observe(&mut self, f: &Frame, budget: Duration, solo: Option<[u16; 2]>) -> Evidence {
        let start = Instant::now();
        if !valid(f) {
            return self.reset(Phase::Invalid);
        }
        if self.last.is_some_and(|(epoch, seq, stamp)| {
            f.epoch < epoch || f.stamp <= stamp || (f.epoch == epoch && seq >= f.seq)
        }) {
            return self.reset(Phase::Late);
        }
        self.last = Some((f.epoch, f.seq, f.stamp));
        if f.age.saturating_add(f.cost) > 500_000 {
            return self.reset(Phase::Late);
        }
        if f.rows < 116 || f.cols < 137 || f.edge.len() < 27 {
            return self.reset(Phase::NoBoundary);
        }
        self.epoch = self.epoch.max(1);
        let now = View {
            seq: f.seq,
            stamp: f.stamp,
            geometry: [f.epoch, f.w, f.h],
            cells: f.cells.clone(),
            edge: f.edge.clone(),
            sites: f.sites.clone(),
            blobs: features(f),
            bars: f.rails.clone(),
            solo,
        };
        let mut drift = 0;
        let mut phase = Phase::Observing;
        if let Some(prev) = self.previous.back() {
            drift = grid_drift(&prev.cells, &now.cells).max(grid_drift(
                self.origin.as_ref().map_or(&prev.cells, |a| &a.cells),
                &now.cells,
            ));
            if prev.geometry != now.geometry
                || now.stamp - prev.stamp > 18_000_000
                || prev.seq >= now.seq
                || drift > 214
                || !anchorage(&prev.edge, &now.edge)
                || self
                    .origin
                    .as_ref()
                    .is_some_and(|a| !anchorage(&a.edge, &now.edge))
            {
                self.reset(Phase::Changed);
                phase = Phase::Changed;
            }
        }
        if self.origin.is_none() {
            self.origin = Some(Anchor {
                cells: now.cells.clone(),
                edge: now.edge.clone(),
            });
        }
        let mut out = Evidence::new(phase, self.epoch);
        out.drift = drift;
        out.tracked = self.previous.len() + 1;
        out.sample_rows = now.edge.len();
        // Bind the edge display to this observation before rotating the window.
        // No subsequent caller can splice in another observation's edge.
        for &[y, x, z] in &now.edge {
            if (40..440).contains(&y) {
                let row = usize::from((y - 40) / 25);
                for i in [x, z] {
                    out.rim[row] |= 1u32 << ((i - 100) / 25);
                }
            }
        }
        if self.previous.len() == 2 && now.stamp - self.previous[0].stamp >= 1_250_000 {
            let rails = now
                .bars
                .iter()
                .filter(|bar| self.previous.iter().all(|p| repeated_bar(bar, p)))
                .count();
            out.points = now
                .blobs
                .iter()
                .filter(|b| {
                    b.strength >= 96
                        && self.previous.iter().all(|p| {
                            p.blobs
                                .iter()
                                .any(|c| dist(c.at, b.at) <= 16 && c.width.abs_diff(b.width) <= 20)
                        })
                })
                .cloned()
                .collect();
            out.sites = now
                .sites
                .iter()
                .filter(|s| {
                    self.previous
                        .iter()
                        .all(|p| p.sites.iter().any(|a| same_site(s, a)))
                })
                .copied()
                .collect();
            out.phase = Phase::Partial;
            // The one-card adapter measures two actual edges again on each
            // frame. Empty neighbours corroborate the strip but are never
            // promoted to a multi-card ruler or exposed as inventory.
            let inventory = if let Some([l, r]) = solo {
                l >= 40
                    && r <= 440
                    && (29..=86).contains(&r.saturating_sub(l))
                    && self.previous.iter().all(|p| {
                        p.solo
                            .is_some_and(|[a, b]| l.abs_diff(a) <= 2 && r.abs_diff(b) <= 2)
                    })
            } else {
                out.bar = Ruler::from_rails(&now.bars).filter(|r| {
                    self.previous.iter().all(|p| {
                        p.solo.is_none()
                            && Ruler::from_rails(&p.bars).is_some_and(|b| r.compatible(&b))
                    })
                });
                out.pitch_tenths = out.bar.as_ref().map_or(0, |r| r.step_tenths);
                rails >= 4 && out.pitch_tenths > 0
            };
            if f.age
                .saturating_add(f.cost)
                .saturating_add(start.elapsed().as_micros() as u64)
                > 500_000
            {
                return self.reset(Phase::Late);
            }
            if out.points.len() >= 4 && !out.sites.is_empty() && inventory {
                out.routes = rank(
                    &out.points,
                    &out.sites,
                    &now.cells,
                    start,
                    budget,
                    self.current.as_ref(),
                );
                if f.age
                    .saturating_add(f.cost)
                    .saturating_add(start.elapsed().as_micros() as u64)
                    > 500_000
                {
                    return self.reset(Phase::Late);
                }
                if out.routes.selected.is_some() {
                    out.phase = Phase::Estimates;
                }
            }
        }
        self.current = out.routes.selected.map(|p| Choice::new(p, &out.sites));
        if self.previous.len() == 2 {
            self.previous.pop_front();
        }
        self.previous.push_back(now);
        out
    }
}
