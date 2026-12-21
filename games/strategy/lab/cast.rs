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
        let [(a, t0), (b, t1), (c, t2)] = self.samples;
        // A wall can turn a group away from the core. Lead a boost more
        // than a heal. No heading is better than a guessed inward heading.
        let first = delta(b, a);
        let last = delta(c, b);
        let dir = delta(c, a);
        if t0 == 0
            || t2 - t0 < 750_000
            || dot(first, last) <= 0
            || dot(dir, dir) < 18 * 18
            || dot(first, last).pow(2) < dot(first, first) * dot(last, last) / 2
        {
            return bounded(c);
        }
        let (horizon, limit) = if radius == 0 {
            // Unknown tile pitch prevents a coverage claim. A short lead in
            // screen space still fits inside the observed motion patch. Limit
            // it to the last step and reject flicker, speed jumps and turns.
            let dt = [(t1 - t0) as f32, (t2 - t1) as f32];
            let u = (dot(first, first) as f32).sqrt();
            let v = (dot(last, last) as f32).sqrt();
            if dt.iter().any(|t| !(400_000.0..=3_500_000.0).contains(t))
                || u.min(v) < 9.0
                || (dot(first, last) as f32) < 0.9 * u * v
                || !(0.5..=2.0).contains(&(u * dt[1] / (v * dt[0])))
            {
                return bounded(c);
            }
            if heal {
                (650_000.0, v.min(15.0))
            } else {
                (1_200_000.0, v.min(30.0))
            }
        } else if heal {
            (1_800_000.0, 0.18 * 3.0 * f32::from(radius))
        } else {
            (3_600_000.0, 0.40 * 3.0 * f32::from(radius))
        };
        let fraction = (horizon / (t2 - t0) as f32).min(limit / (dot(dir, dir) as f32).sqrt());
        let at = |i: usize| {
            (f32::from(c[i]) + fraction * (f32::from(c[i]) - f32::from(a[i]))).round() as u16
        };
        bounded([at(0), at(1)])
    }
}

// A midpoint between two forecasts can miss the group at cast time.
// On a measured field the lead must fit at both ends of the short path.
// The same check applies before a second group earns any coverage credit.
fn aim(groups: &[Option<Front>; 3], now: &[Track; 3], lane: usize, radius: u16) -> (Point, u32) {
    let lead = groups[lane].unwrap();
    if radius == 0 {
        return (lead.center, u32::from(lead.level) * 32);
    }
    let rr = 9 * i32::from(radius).pow(2);
    let at = |i: usize| now[i].samples[2].0;
    let midpoint = |a: Point, b: Point| std::array::from_fn(|i| (a[i] + b[i]) / 2);
    let mut best = ([0; 2], 0);
    for (j, other) in groups.iter().enumerate() {
        let Some(other) = other else { continue };
        for center in [
            midpoint(lead.center, other.center),
            bounded(midpoint(at(lane), at(j))),
        ] {
            if 4 * separation(center, lead.center).max(separation(center, at(lane))) > 3 * rr {
                continue;
            }
            let mut merit = u32::from(lead.level) * 32;
            for (i, g) in groups.iter().enumerate() {
                let Some(g) = g else { continue };
                let future = separation(center, g.center);
                let current = separation(center, at(i));
                if future < rr && current < rr {
                    merit += u32::from(g.level) * (96 - 16 * (2 * future + current) / rr) as u32;
                }
            }
            if merit > best.1 || (merit == best.1 && center == lead.center) {
                best = (center, merit);
            }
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
        let ([x, y], s) = aim(&boost, tracks, i, radius);
        let ([u, v], t) = aim(&heal, tracks, i, radius);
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
        assert_eq!(track.project(0, false), [629, 160]);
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
    fn unknown_zoom_uses_only_consistent_screen_motion() {
        let aim = |p: [Point; 3], dt: u64| {
            let mut t = Track::default();
            for (i, q) in p.into_iter().enumerate() {
                t.observe(Some(q), 1 + i as u64 * dt);
            }
            [t.project(0, false), t.project(0, true)]
        };
        let straight = [[460, 163], [475, 163], [490, 163]];
        assert_eq!(aim(straight, 1_000_000), [[500, 163], [495, 163]]);
        assert_eq!(aim(straight, 100_000), [[490, 163]; 2]);
        assert_eq!(
            aim([[460, 163], [463, 163], [490, 163]], 1_000_000),
            [[490, 163]; 2]
        );
        assert_eq!(
            aim([[460, 163], [475, 163], [490, 171]], 1_000_000),
            [[490, 171]; 2]
        );
        assert_eq!(
            aim([[460, 163], [448, 163], [436, 163]], 2_000_000),
            [[429, 163], [432, 163]]
        );
    }

    #[test]
    fn sharing_must_cover_the_current_group_as_well_as_its_projection() {
        let mut tracks = [Track::default(); 3];
        for (i, x) in [380, 390, 400].into_iter().enumerate() {
            tracks[0].observe(Some([x, 240]), 1_000_000 * (i + 1) as u64);
        }
        let mut groups = [None; 3];
        groups[0] = Some(Front {
            lane: 1,
            level: 52,
            center: [400, 240],
        });
        groups[1] = Some(Front {
            lane: 2,
            level: 50,
            center: [500, 240],
        });
        tracks[1].observe(Some([500, 240]), 3_000_000);
        let (lanes, _) = targets(&groups, &tracks, 50);
        for (i, point) in [[400, 240], [500, 240]].into_iter().enumerate() {
            for k in [2, 4] {
                let aim = [lanes[i][k], lanes[i][k + 1]];
                assert!(
                    separation(aim, point) < 9 * 50 * 50,
                    "{point:?} outside {aim:?}"
                );
                assert!(separation(aim, tracks[i].project(50, k == 4)) < 9 * 50 * 50);
            }
        }
        // Bringing the second front closer offers an aim shared at both times.
        tracks[1].observe(Some([480, 240]), 4_000_000);
        let (lanes, _) = targets(&groups, &tracks, 50);
        assert!(lanes[0][2] > 430 && lanes[0][2] < 450);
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
