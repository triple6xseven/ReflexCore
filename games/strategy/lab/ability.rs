//! A health strip is local to one verified portrait in one capture session.
//! Measure its visible length in pixels. Equipment and ability type stay unknown.
use super::super::H;
use super::{bar_green, status_start, Card, W};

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
        if len < c.width / 2 || (start + len..=end).any(|x| on(&x)) {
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

#[derive(Default)]
pub(super) struct Guard {
    full: Option<Fill>,
    sample: Option<Fill>,
    time: u64,
    streak: u8,
    low: u8,
}

impl Guard {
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
