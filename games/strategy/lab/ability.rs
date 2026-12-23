//! A health strip is local to one verified portrait in one capture session.
//! Measure its visible length in pixels. Equipment and ability type stay unknown.
use super::super::H;
use super::{bar_green, status_start, Card, Thumb, W};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Fill {
    left: usize,
    row: usize,
    len: usize,
}

impl Fill {
    fn aligned(self, old: Self) -> bool {
        self.left.abs_diff(old.left) <= 2 && self.row.abs_diff(old.row) <= 1
    }
}

// Require two contiguous green rows in the same HUD band. Do not extrapolate
// from the portrait, a single pixel row, an outline or a different color.
fn measure(px: &[u8], c: Card) -> Option<Fill> {
    if !(32..=52).contains(&c.width) || c.x >= W || c.bottom < c.width * 2 || c.bottom >= H {
        return None;
    }
    let half = c.width * 7 / 16;
    let left = c.x.checked_sub(half)?;
    let end = c.x + half;
    if end >= W {
        return None;
    }
    let top = c.bottom - c.width * 5 / 4;
    let first = status_start(px, c);
    if first <= top.saturating_sub(9) {
        return None;
    }
    let green = |x, y| bar_green(px, x, y);
    let mut best: Option<Fill> = None;
    for row in first..=top + 6 {
        let on = |&x: &usize| green(x, row) && green(x, row + 1);
        let Some(start) = (left..=left + 4).find(on) else {
            continue;
        };
        let len = (start..=end).take_while(on).count();
        // A 16 px minimum is part of the controller and Studio contract.
        // Establishing a bar still requires three near-full readings.
        if len < 16 || (start + len..=end).any(|x| on(&x)) {
            continue;
        }
        let fill = Fill {
            left: start,
            row,
            len,
        };
        if let Some(other) = best {
            if other.row.abs_diff(row) > 3 || other.left.abs_diff(start) > 2 {
                return None;
            }
            if other.len >= len {
                continue;
            }
        }
        best = Some(fill);
    }
    best
}

// Wide cards can carry a five-row gauge above the selection border.
// Require both end caps and both rails. With a blended fifth row, also
// require a second upper rail. The scenery above
// the bar can be green, so color alone is never a deployment receipt.
fn wide_raised(px: &[u8], c: Card) -> Option<Fill> {
    let half = c.width * 3 / 7;
    let left = c.x.checked_sub(half)?;
    let end = c.x + half;
    if left < 5 || end + 5 >= W {
        return None;
    }
    let top = c.bottom - c.width * 5 / 4;
    let dark = |x, y, limit| super::pixel(px, x, y).into_iter().all(|v| v < limit);
    let rail = |y| (left..=end).filter(|&x| dark(x, y, 105)).count() >= half * 2 - 3;
    let mut found = None;
    for row in top - 16..=top - 10 {
        if !rail(row - 1) || !rail(row + 5) {
            continue;
        }
        let rows = if rail(row - 2) { 4 } else { 5 };
        let mut lengths = [0; 5];
        let mut starts = [0; 5];
        for i in 0..rows {
            let y = row + i;
            let on = |&x: &usize| bar_green(px, x, y);
            if (left - 5..=left + 1).filter(|&x| dark(x, y, 85)).count() < 2
                || (end - 1..=end + 5).filter(|&x| dark(x, y, 85)).count() < 2
                || (left - 5..left).chain(end + 1..=end + 5).any(|x| on(&x))
            {
                break;
            }
            let Some(start) = (left..=left + 3).find(on) else {
                break;
            };
            let len = (start..=end).take_while(on).count();
            if !(16..=46).contains(&len) || (start + len..=end).any(|x| on(&x)) {
                break;
            }
            starts[i] = start;
            lengths[i] = len;
        }
        if lengths[rows - 1] == 0
            || (1..rows).any(|i| starts[i] != starts[0] || lengths[i].abs_diff(lengths[0]) > 1)
        {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(Fill {
            left: starts[0],
            row,
            len: lengths[0],
        });
    }
    found
}

// The equipped portrait lifts a framed gauge above the troop strip.
// In that band grass can pass a color test. Require a framed four-row
// gauge and the same registered left edge throughout the decline.
fn raised(px: &[u8], c: Card) -> Option<Fill> {
    if c.x >= W || c.bottom >= H || !matches!(c.width, 36..=44 | 56..=58) || c.bottom < c.width * 2
    {
        return None;
    }
    if c.width >= 56 {
        return wide_raised(px, c);
    }
    let half = c.width * 7 / 16;
    let left = c.x.checked_sub(half)?;
    let end = c.x + half;
    if end >= W {
        return None;
    }
    let top = c.bottom - c.width * 5 / 4;
    let dark = |row, limit| {
        (left..=end)
            .filter(|&x| super::pixel(px, x, row).into_iter().all(|v| v < limit))
            .count()
    };
    let mut found = None;
    let span = half * 5 / 3;
    for row in top - 16..=top - 9 {
        if dark(row - 1, 105) < span {
            continue;
        }
        // Some skins replace the roster art and blend the bottom rail
        // into the portrait. Require a second upper rail and dark cores
        // on both sides before accepting that blended lower edge.
        let lower = dark(row + 4, 65);
        let blended = || {
            lower * 5 >= half * 4
                && dark(row + 4, 105) >= span
                && dark(row - 1, 65) * 5 >= half * 4
                && dark(row - 2, 105) >= span
        };
        // A bright portrait can completely replace the lower rail.
        // Require two solid upper rails, the dark end cap on every
        // fill row, a sharp lower edge and no spill into either neighbor.
        let capped = || {
            let span = 2 * half + 1;
            left >= 5
                && end + 5 < W
                && dark(row - 2, 65) == span
                && dark(row - 1, 65) == span
                && !(left..=end).any(|x| bar_green(px, x, row + 4))
                && (row..row + 4).all(|y| {
                    dark(y, 65) >= 2
                        && (end + 1..=end + 5)
                            .filter(|&x| super::pixel(px, x, y).into_iter().all(|v| v < 65))
                            .count()
                            >= 2
                        && !(left - 5..left)
                            .chain(end + 1..=end + 5)
                            .any(|x| bar_green(px, x, y))
                })
        };
        if lower < span && !blended() && !capped() {
            continue;
        }
        let filled = |&x: &usize| (row..row + 4).all(|y| bar_green(px, x, y));
        let Some(start) = (left..=left + 3).find(filled) else {
            continue;
        };
        let len = (start..=end).take_while(filled).count();
        if len < 16 || (start + len..=end).any(|x| filled(&x)) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(Fill {
            left: start,
            row,
            len,
        });
    }
    found
}

// A deployed hero can show a different portrait from its roster card.
// Remember a lit, calibrated band only for short-lived visual readback.
// This reference cannot set or restore the health tracker's votes.
#[derive(Clone, Copy)]
pub(super) struct LitPortrait {
    face: Thumb,
    band: Fill,
    stamp: u64,
}

impl LitPortrait {
    pub(super) fn reference(&self, px: &[u8], c: Card, stamp: u64) -> Option<&Thumb> {
        if !(400_000..=18_000_000).contains(&stamp.saturating_sub(self.stamp)) {
            return None;
        }
        let fill = raised(px, c)?;
        (fill.aligned(self.band) && fill.len <= self.band.len + 1).then_some(&self.face)
    }
}

#[derive(Default)]
pub(super) struct Guard {
    full: Option<Fill>,
    sample: Option<Fill>,
    time: u64,
    streak: u8,
    low: u8,
}

impl Guard {
    pub(super) fn lit(&self, face: Thumb) -> Option<LitPortrait> {
        Some(LitPortrait {
            face,
            band: self.full?,
            stamp: self.time,
        })
    }

    // Support can take several seconds. Keep the existing full scale
    // current on those same frames without granting an ability vote.
    pub(super) fn maintain(&mut self, px: &[u8], c: Card, stamp: u64) {
        if self.full.is_some() {
            self.elevated(px, c, stamp);
            self.low = 0;
        }
    }

    // Only a slot observed in its raised selection twice can reach this
    // path. Do not initialize a gauge from a short or displaced segment.
    pub(super) fn elevated(&mut self, px: &[u8], c: Card, stamp: u64) -> Option<[usize; 3]> {
        let fill = raised(px, c)?;
        if self.full.is_none() && fill.len * 4 < c.width * 3 {
            return None;
        }
        Some(self.update(fill, c.width, stamp))
    }

    // Only the ability watch can continue following a bar too short to
    // establish a deployment. Require the calibrated left edge and
    // a fresh, aligned sample. A gap or a missing portrait ends continuity.
    pub(super) fn continuing(&self, px: &[u8], c: Card, stamp: u64) -> bool {
        let Some(full) = self.full else {
            return false;
        };
        (400_000..=4_500_000).contains(&stamp.saturating_sub(self.time))
            && measure(px, c).is_some_and(|fill| {
                fill.aligned(full)
                    && full.left.abs_diff(fill.left) <= 1
                    && fill.len < full.len
                    && self.sample.is_some_and(|old| fill.aligned(old))
            })
    }

    // Three dim frames must still identify the same shrinking bar.
    // They never establish a baseline or authorize another press.
    pub(super) fn dim(&mut self, px: &[u8], c: Card, stamp: u64) {
        if self.full.is_some() {
            self.observe(px, Some(c), stamp);
            self.low = 0;
        } else {
            *self = Self::default();
        }
    }

    pub(super) fn observe(&mut self, px: &[u8], card: Option<Card>, stamp: u64) -> [usize; 3] {
        let Some((c, fill)) = card.and_then(|c| measure(px, c).map(|fill| (c, fill))) else {
            *self = Self::default();
            return [0; 3];
        };
        self.update(fill, c.width, stamp)
    }

    fn update(&mut self, fill: Fill, width: usize, stamp: u64) -> [usize; 3] {
        // The owner can be busy with the last cleanup pair. The old full
        // width remains a scale reference, never a vote for a later order.
        let dt = stamp.saturating_sub(self.time);
        if dt == 0 || dt > 50_000_000 || self.full.is_some_and(|f| !fill.aligned(f)) {
            *self = Self::default();
        }
        let prior = self.sample;
        self.sample = Some(fill);
        self.time = stamp;
        let close = (400_000..=4_500_000).contains(&dt) && prior.is_some_and(|p| fill.aligned(p));
        if self.full.is_none() {
            if fill.len * 4 < width * 3 {
                self.streak = 0;
            } else if close && prior.is_some_and(|p| p.len.abs_diff(fill.len) <= 1) {
                self.streak = self.streak.saturating_add(1);
            } else {
                self.streak = 1;
            }
            if self.streak >= 3 {
                self.full = Some(fill);
            }
            return [0; 3];
        }
        let full = self.full.map_or(0, |f| f.len);
        if fill.len > full + 1 {
            *self = Self::default();
            return [0; 3];
        }
        // Three fresh low observations. Ignore isolated damage-colored
        // flashes and clear the vote if the strip starts filling again.
        let low = fill.len * 4 <= full * 3;
        self.low = if !low {
            0
        } else if close && prior.is_some_and(|p| fill.len <= p.len) {
            self.low.saturating_add(1)
        } else {
            1
        };
        [full, fill.len, usize::from(self.low >= 3)]
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::BYTES;
    use super::*;

    fn patch(px: &mut [u8], y: usize, left: usize, len: usize, color: [u8; 3]) {
        for x in left..left + len {
            let at = (y * W + x) * 4;
            px[at..at + 3].copy_from_slice(&color);
        }
    }

    #[test]
    fn one_upper_rail_requires_a_fifth_matching_row() {
        let c = super::super::cell(418, 61);
        let mut px = vec![156; BYTES];
        for y in [449, 455] {
            patch(&mut px, y, 394, 49, [60; 3]);
        }
        let row = |px: &mut [u8], y: usize, n: usize| {
            patch(px, y, 390, 57, [30; 3]);
            patch(px, y, 395, n, [32, 215, 72]);
        };
        for y in 450..=453 {
            row(&mut px, y, 44);
        }
        assert!(raised(&px, c).is_none());
        row(&mut px, 454, 37);
        assert!(raised(&px, c).is_none());
        row(&mut px, 454, 44);
        assert_eq!(raised(&px, c).unwrap().len, 44);
        patch(&mut px, 455, 394, 10, [156; 3]);
        assert!(raised(&px, c).is_none());
    }

    #[test]
    fn wide_raised_bar_needs_selection_geometry_and_a_stable_decline() {
        let c = super::super::cell(479, 61);
        let mut px = vec![156; BYTES];
        let mut guard = Guard::default();
        let fill = |px: &mut [u8], length| {
            for y in 449..=452 {
                patch(px, y, 451, 57, [30; 3]);
                patch(px, y, 456, length, [32, 215, 72]);
            }
        };
        fill(&mut px, 45);
        assert!(raised(&px, c).is_none());
        for y in [447, 448, 454] {
            patch(&mut px, y, 455, 49, [60; 3]);
        }
        let stable = px.clone();
        for (x, y, n, color) in [
            (450, 451, 6, [156; 3]),
            (501, 450, 8, [156; 3]),
            (471, 449, 1, [156; 3]),
            (455, 454, 16, [156; 3]),
            (451, 452, 4, [32, 215, 72]),
            (455, 447, 9, [156; 3]),
        ] {
            let mut other = stable.clone();
            patch(&mut other, y, x, n, color);
            assert!(raised(&other, c).is_none(), "{x} {y}");
        }
        for i in 1..=3 {
            assert_eq!(guard.elevated(&px, c, i * 1_200_000), Some([0; 3]));
        }
        // A separate sweep on the same support frames must keep the
        // scale across a long wave without carrying votes into watch.
        let mut support = Guard::default();
        for i in 1..=4 {
            support.elevated(&px, c, i * 1_200_000);
        }
        fill(&mut px, 32);
        for i in 5..=53 {
            support.maintain(&px, c, i * 1_200_000);
        }
        for i in 54..=56 {
            assert_eq!(
                support.elevated(&px, c, i * 1_200_000),
                Some([45, 32, usize::from(i == 56)])
            );
        }
        fill(&mut px, 45);
        fill(&mut px, 36);
        assert!(Guard::default().elevated(&px, c, 4_800_000).is_none());
        assert_eq!(guard.elevated(&px, c, 4_800_000), Some([45, 36, 0]));
        fill(&mut px, 32);
        for i in 5..=7 {
            assert_eq!(
                guard.elevated(&px, c, i * 1_200_000),
                Some([45, 32, usize::from(i == 7)])
            );
        }
    }

    #[test]
    fn lifted_strip_requires_both_rails_and_owns_its_decline() {
        let c = super::super::cell(414, 44);
        let mut px = vec![156; BYTES];
        let mut guard = Guard::default();
        for row in 471..475 {
            patch(&mut px, row, 397, 33, [32, 215, 72]);
        }
        assert!(raised(&px, c).is_none());
        patch(&mut px, 470, 397, 35, [78; 3]);
        assert!(raised(&px, c).is_none());
        patch(&mut px, 475, 397, 35, [36; 3]);
        assert_eq!(raised(&px, c).unwrap().len, 33);
        for i in 1..=3 {
            assert_eq!(guard.elevated(&px, c, i * 1_200_000), Some([0; 3]));
        }
        for row in 471..475 {
            patch(&mut px, row, 419, 11, [39; 3]);
        }
        assert!(Guard::default().elevated(&px, c, 1_200_000).is_none());
        for i in 4..=6 {
            assert_eq!(
                guard.elevated(&px, c, i * 1_200_000),
                Some([33, 22, usize::from(i == 6)])
            );
        }
        // One unreadable frame can interrupt health tracking while the
        // subsequent readback still has to match this exact portrait band.
        let face = [[30, 60, 170]; 64];
        assert!(Guard::default().lit(face).is_none());
        let lit = guard.lit(face).unwrap();
        guard.observe(&px, None, 8_400_000);
        assert!(guard.lit(face).is_none());
        assert_eq!(lit.reference(&px, c, 9_600_000), Some(&face));
        assert!(lit.reference(&px, c, 7_200_000).is_none());
        assert!(lit.reference(&px, c, 25_200_001).is_none());
        let other = super::super::cell(458, 44);
        assert!(lit.reference(&px, other, 9_600_000).is_none());
        patch(&mut px, 472, 409, 1, [12; 3]);
        assert!(lit.reference(&px, c, 9_600_000).is_none());
        assert!(raised(&px, c).is_none());
    }

    #[test]
    fn blended_rail_needs_two_upper_rows_and_a_dark_core() {
        let c = super::super::cell(369, 44);
        let mut px = vec![156; BYTES];
        for row in 474..478 {
            patch(&mut px, row, 354, 31, [32, 215, 72]);
        }
        patch(&mut px, 473, 352, 35, [78; 3]);
        patch(&mut px, 473, 360, 17, [35; 3]);
        patch(&mut px, 478, 354, 31, [78; 3]);
        patch(&mut px, 478, 361, 15, [35; 3]);
        assert!(raised(&px, c).is_none());
        patch(&mut px, 472, 352, 35, [78; 3]);
        let mut guard = Guard::default();
        for i in 1..=4 {
            let expected = if i == 4 { [31, 31, 0] } else { [0; 3] };
            assert_eq!(guard.elevated(&px, c, i * 1_200_000), Some(expected));
        }
        patch(&mut px, 478, 361, 15, [78; 3]);
        assert!(raised(&px, c).is_none());
    }

    #[test]
    fn bright_portrait_needs_a_closed_gauge_after_selection() {
        let c = super::super::cell(457, 44);
        let mut px = vec![156; BYTES];
        let green = [32, 215, 72];
        for y in 472..474 {
            patch(&mut px, y, 440, 35, [28; 3]);
        }
        for y in 474..478 {
            patch(&mut px, y, 442, 30, green);
            patch(&mut px, y, 440, 2, [28; 3]);
            patch(&mut px, y, 475, 2, [28; 3]);
        }
        let mut guard = Guard::default();
        for i in 1..=4 {
            let expected = if i == 4 { [30, 30, 0] } else { [0; 3] };
            assert_eq!(guard.elevated(&px, c, i * 1_200_000), Some(expected));
        }
        for (x, y, color) in [
            (460, 472, [156; 3]),
            (475, 476, [156; 3]),
            (440, 475, [156; 3]),
            (439, 474, green),
            (479, 475, green),
            (455, 478, green),
            (451, 476, [30; 3]),
        ] {
            let mut other = px.clone();
            patch(&mut other, y, x, 1, color);
            assert!(raised(&other, c).is_none(), "{x} {y}");
        }
        for y in 474..478 {
            patch(&mut px, y, 462, 10, [35; 3]);
        }
        assert!(Guard::default().elevated(&px, c, 1_200_000).is_none());
        for i in 5..=7 {
            assert_eq!(
                guard.elevated(&px, c, i * 1_200_000),
                Some([30, 20, usize::from(i == 7)])
            );
        }
    }

    #[test]
    fn separate_divider_and_single_strip_required() {
        let c = super::super::cell(407, 44);
        let mut px = vec![0; BYTES];
        let bright = [30, 200, 60];
        patch(&mut px, 482, 390, 35, bright);
        patch(&mut px, 483, 390, 35, bright);
        assert!(measure(&px, c).is_none());
        patch(&mut px, 477, 0, W, [156; 3]);
        assert_eq!(measure(&px, c).unwrap().len, 35);
        patch(&mut px, 482, 401, 1, [0; 3]);
        assert!(measure(&px, c).is_none());
        patch(&mut px, 482, 401, 1, bright);
        patch(&mut px, 488, 390, 35, bright);
        patch(&mut px, 489, 390, 35, bright);
        assert!(measure(&px, c).is_none());
    }

    #[test]
    fn only_a_calibrated_portrait_can_follow_a_short_fill() {
        let c = super::super::cell(407, 44);
        let mut px = vec![0; BYTES];
        patch(&mut px, 477, 0, W, [156; 3]);
        let bar = |px: &mut [u8], left, n| {
            for y in 482..=483 {
                patch(px, y, 387, 42, [12; 3]);
                patch(px, y, left, n, [30, 200, 60]);
            }
        };
        let mut g = Guard::default();
        let step = 1_200_000;
        bar(&mut px, 390, 18);
        assert!(!g.continuing(&px, c, step));
        assert!(!super::super::health_strip(&px, c));
        bar(&mut px, 390, 35);
        for i in 1..=4 {
            g.observe(&px, Some(c), i * step);
        }
        bar(&mut px, 390, 18);
        assert!(!g.continuing(&px, c, 4 * step));
        assert!(!g.continuing(&px, c, 8 * step));
        bar(&mut px, 393, 18);
        assert!(!g.continuing(&px, c, 5 * step));
        bar(&mut px, 390, 15);
        assert!(!g.continuing(&px, c, 5 * step));
        for (i, n) in [20, 19, 18].into_iter().enumerate() {
            bar(&mut px, 390, n);
            let now = (5 + i as u64) * step;
            assert!(g.continuing(&px, c, now));
            assert_eq!(g.observe(&px, Some(c), now), [35, n, usize::from(i == 2)]);
        }
        for i in 8..=10 {
            assert!(g.continuing(&px, c, i * step));
            g.dim(&px, c, i * step);
            assert_eq!(g.low, 0);
        }
        g.observe(&px, None, 11 * step);
        assert!(!g.continuing(&px, c, 12 * step));
        bar(&mut px, 390, 35);
        for i in 12..=16 {
            g.dim(&px, c, i * step);
        }
        assert!(g.full.is_none());
    }

    #[test]
    fn repeated_drop_only_in_same_live_band_after_calibration() {
        let mut g = Guard::default();
        let mut clock = 0;
        let mut see = |len, dt, left| {
            clock += dt;
            g.update(
                Fill {
                    left,
                    row: 482,
                    len,
                },
                44,
                clock,
            )
        };
        let step = 1_000_000;
        for len in [24, 23, 24, 35, 35, 35] {
            assert_eq!(see(len, step, 390), [0; 3]);
        }
        assert_eq!(see(26, step, 390), [35, 26, 0]);
        assert_eq!(see(25, step, 390), [35, 25, 0]);
        assert_eq!(see(26, step, 390), [35, 26, 0]);
        assert_eq!(see(26, 7 * step, 390), [35, 26, 0]);
        assert_eq!(see(25, step, 390), [35, 25, 0]);
        assert_eq!(see(24, step, 390), [35, 24, 1]);
        assert_eq!(see(32, step, 390), [35, 32, 0]);
        assert_eq!(see(24, step, 394), [0; 3]);
        for _ in 0..3 {
            see(35, step, 390);
        }
        assert_eq!(see(24, 0, 390), [0; 3]);
        for _ in 0..3 {
            see(35, step, 390);
        }
        assert_eq!(see(24, 51 * step, 390), [0; 3]);
    }
}
