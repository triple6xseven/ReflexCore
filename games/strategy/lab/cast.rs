//! Forecast a short displacement on each approach from fresh motion only.
//! A front is a cluster of changing pixels, not a troop or a health reading.
use super::Front;

type Point = [u16; 2];

#[derive(Default, Clone, Copy)]
pub(super) struct Track {
    samples: [(Point, u64); 3],
}

fn delta(a: Point, b: Point) -> [i32; 2] {
    [
        3 * (i32::from(a[0]) - i32::from(b[0])),
        4 * (i32::from(a[1]) - i32::from(b[1])),
    ]
}

fn dot(a: [i32; 2], b: [i32; 2]) -> i32 {
    a[0] * b[0] + a[1] * b[1]
}

fn separation(a: Point, b: Point) -> i32 {
    let v = delta(a, b);
    dot(v, v)
}

fn bounded([x, y]: Point) -> Point {
    [x.clamp(208, 752), y.clamp(70, 405)]
}

impl Track {
    pub(super) fn observe(&mut self, spot: Option<Point>, stamp: u64) {
        let Some(p) = spot else {
            *self = Self::default();
            return;
        };
        let (old, t) = self.samples[2];
        if stamp <= t || stamp - t > 4_500_000 || separation(p, old) > 108 * 108 {
            *self = Self::default();
        }
        self.samples.rotate_left(1);
        self.samples[2] = (p, stamp);
    }

    fn project(&self, radius: u16, heal: bool) -> Point {
        let [(a, t0), (b, _), (c, t2)] = self.samples;
        // A wall can turn a group away from the core. Lead a boost more
        // than a heal. No heading is better than a guessed inward heading.
        let first = delta(b, a);
        let last = delta(c, b);
        let dir = delta(c, a);
        if radius == 0
            || t0 == 0
            || t2 - t0 < 750_000
            || dot(first, last) <= 0
            || dot(dir, dir) < 18 * 18
            || dot(first, last).pow(2) < dot(first, first) * dot(last, last) / 2
        {
            return bounded(c);
        }
        let max_lead = if heal { 0.18 } else { 0.40 };
        let horizon = if heal { 1_800_000.0 } else { 3_600_000.0 };
        let fraction = (horizon / (t2 - t0) as f32)
            .min(max_lead * 3.0 * f32::from(radius) / (dot(dir, dir) as f32).sqrt());
        let at = |i: usize| {
            (f32::from(c[i]) + fraction * (f32::from(c[i]) - f32::from(a[i]))).round() as u16
        };
        bounded([at(0), at(1)])
    }
}

// Compare single and shared footprints. Never count two overlapping bands
// within one lane as separate groups. A shared aim must still cover its lead.
fn aim(groups: &[Option<Front>; 3], lane: usize, radius: u16) -> (Point, u32) {
    let lead = groups[lane].unwrap();
    let mut best = (lead.center, u32::from(lead.level) * 32);
    if radius == 0 {
        return best;
    }
    let rr = 9 * i32::from(radius).pow(2);
    for other in groups.iter().flatten() {
        let center = std::array::from_fn(|i| (lead.center[i] + other.center[i]) / 2);
        if 4 * separation(center, lead.center) > 3 * rr {
            continue;
        }
        let mut merit = u32::from(lead.level) * 32;
        for g in groups.iter().flatten() {
            let d = separation(center, g.center);
            if d < rr {
                merit += u32::from(g.level) * (96 - 48 * d / rr) as u32;
            }
        }
        if merit > best.1 || (merit == best.1 && center == lead.center) {
            best = (center, merit);
        }
    }
    best
}

pub(super) fn targets(
    fronts: &[Option<Front>; 3],
    tracks: &[Track; 3],
    radius: u16,
) -> ([[u16; 6]; 3], [u16; 2]) {
    let predict = |heal| {
        std::array::from_fn(|i| {
            fronts[i].map(|f| Front {
                center: tracks[i].project(radius, heal),
                ..f
            })
        })
    };
    let boost = predict(false);
    let heal = predict(true);
    let mut best = [0; 2];
    let mut scores = [0; 2];
    let lanes = std::array::from_fn(|i| {
        let Some(f) = fronts[i] else { return [0; 6] };
        let ([x, y], s) = aim(&boost, i, radius);
        let ([u, v], t) = aim(&heal, i, radius);
        for (role, score) in [s, t].into_iter().enumerate() {
            if score > scores[role] {
                scores[role] = score;
                best[role] = f.lane;
            }
        }
        [f.lane, f.level, x, y, u, v]
    });
    (lanes, best)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lead_the_measured_turn_not_the_map_center() {
        let mut track = Track::default();
        for (i, p) in [[604, 160], [613, 160], [622, 160]].into_iter().enumerate() {
            track.observe(Some(p), 1_500_000 * (i + 1) as u64);
        }
        assert_eq!(track.project(0, false), [622, 160]);
        assert_eq!(track.project(50, false), [642, 160]);
        assert_eq!(track.project(50, true), [631, 160]);
        track.observe(Some([609, 160]), 6_000_000);
        assert_eq!(track.project(50, false), [609, 160]);
        track.observe(Some([599, 160]), 12_000_000);
        assert_eq!(track.project(50, false), [599, 160]);
        track.observe(None, 13_500_000);
        track.observe(Some([590, 160]), 15_000_000);
        assert_eq!(track.project(50, true), [590, 160]);
    }

    #[test]
    fn shared_coverage_can_outweigh_a_single_peak_only_with_measured_zoom() {
        let mut groups = [None; 3];
        let mut tracks = [Track::default(); 3];
        for (i, (level, center)) in [(50, [240, 260]), (41, [555, 240]), (39, [615, 240])]
            .into_iter()
            .enumerate()
        {
            groups[i] = Some(Front {
                lane: i as u16 + 1,
                level,
                center,
            });
            tracks[i].observe(Some(center), 1_000_000);
        }
        assert_eq!(targets(&groups, &tracks, 0).1, [1, 1]);
        let (lanes, choice) = targets(&groups, &tracks, 50);
        assert_eq!(choice, [2, 2]);
        assert_eq!(lanes[1], [2, 41, 585, 240, 585, 240]);
        assert_eq!(targets(&[None; 3], &tracks, 50), ([[0; 6]; 3], [0, 0]));
    }
}
