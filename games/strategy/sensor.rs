//! Read-only projection. Keep full pixels for one frame only. The caller
//! supplies source identity and monotonic metadata from the existing capture.
use super::{silhouette, Frame, Observer, Phase};
use std::time::Instant;
const WIDTH: usize = 960;
const HEIGHT: usize = 540;

fn normal(p: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut data = vec![0u8; 4 * WIDTH * HEIGHT];
    let col: [usize; WIDTH] = std::array::from_fn(|i| (2 * i + 1) * w / (WIDTH * 2));
    for (i, row) in data.chunks_exact_mut(4 * WIDTH).enumerate() {
        let offset = ((2 * i + 1) * h / (2 * HEIGHT)) * w;
        for (x, to) in row.chunks_exact_mut(4).enumerate() {
            let at = (offset + col[x]) * 4;
            to.copy_from_slice(&p[at..at + 4]);
        }
    }
    data
}
fn pack(img: &[u8]) -> (Vec<u32>, Vec<[u16; 3]>) {
    // 10x10 cells. Only support, edge energy, red line fragments and objectness.
    let mut cells = Vec::with_capacity(96 * 44);
    for cy in 0..44 {
        for cx in 0..96 {
            let mut f = [0u32; 4];
            if (10..86).contains(&cx)
                && cy >= 2
                && !(cy < 12 && (cx < 22 || cx >= 74))
                && !(cy > 34 && (cx < 20 || cx >= 76))
            {
                for y in cy * 10..cy * 10 + 10 {
                    for x in cx * 10..cx * 10 + 10 {
                        let p = 4 * (WIDTH * y + x);
                        let b = img[p] as i32;
                        let g = img[p + 1] as i32;
                        let r = img[p + 2] as i32;

                        let red = r > g + 36 && r > b + 36;
                        let edge = (0..3)
                            .map(|k| {
                                img[p + k].abs_diff(img[p + k + 4]) as i32
                                    + img[p + k].abs_diff(img[p + k + WIDTH * 4]) as i32
                            })
                            .sum::<i32>();
                        f[0] += (edge < 25) as u32;
                        f[1] += (edge > 141) as u32;
                        f[2] += red as u32;
                        f[3] += (edge > 225) as u32;
                    }
                }
            }
            let mut v = 0;
            for i in 0..4 {
                v |= f[i] << (8 * i);
            }
            cells.push(v);
        }
    }
    (cells, rails(img, WIDTH, HEIGHT))
}

// Use the same nearest-neighbor centers as normal(). During a running field
// there is no need to scale, copy or interpret the upper 87% of the scene.
fn rails(img: &[u8], w: usize, h: usize) -> Vec<[u16; 3]> {
    let offsets: [usize; WIDTH] = std::array::from_fn(|x| (2 * x + 1) * w / (WIDTH * 2) * 4);
    let mut strengths = [0u16; WIDTH];
    for y in HEIGHT - 72..HEIGHT - 7 {
        let row = (2 * y + 1) * h / (2 * HEIGHT) * w * 4;
        for x in 40..WIDTH - 25 {
            let at = row + offsets[x];
            let next = row + offsets[x + 1];
            let strength = (0..3)
                .map(|k| u16::from(img[at + k].abs_diff(img[next + k])))
                .sum::<u16>();
            strengths[x] += u16::from(strength > 100);
        }
    }
    let mut rails = Vec::new();
    let mut col = 0;
    let mut last = 0;
    let mut peak = 0;
    for (x, &n) in strengths.iter().enumerate() {
        if n > 28 {
            if x > last + 4 {
                if peak != 0 {
                    rails.push([col as u16, last as u16, peak]);
                }
                col = x;
            }
            peak = if x == col { n } else { peak.max(n) };
            last = x;
        }
    }
    if peak != 0 {
        rails.push([col as u16, last as u16, peak]);
    }
    rails
}

#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub w: usize,
    pub h: usize,
    pub seq: u64,
    pub epoch: u64,
    pub stamp: u64,
    pub age: u64,
}
impl Source {
    pub fn read_bar(&self, pixels: &[u8]) -> Option<super::ruler::Ruler> {
        if self.len_bgra() != Some(pixels.len()) {
            return None;
        }
        super::ruler::Ruler::from_rails(&rails(pixels, self.w, self.h))
    }
    pub fn len_bgra(&self) -> Option<usize> {
        if !(480..=WIDTH).contains(&self.w)
            || !(240..=HEIGHT).contains(&self.h)
            || (self.w * 9).abs_diff(16 * self.h) > 85
            || self.seq == 0
            || self.epoch == 0
            || self.stamp == 0
        {
            return None;
        }
        Some(self.w * self.h * 4)
    }
}

/// Fixed-size display packet. No offsets, identities, names, labels or raw pixels.
#[derive(Debug)]
pub struct Reading {
    pub status: u32,
    pub stats: [u32; 18],
    pub rows: [[u32; 4]; 16],
}
impl Observer {
    pub fn sample(&mut self, source: Source, pixels: &[u8]) -> Option<Reading> {
        let start = Instant::now();
        self.sample_timed(source, pixels, || {
            start.elapsed().as_micros().min(u32::MAX as u128) as u32
        })
    }

    pub(super) fn sample_timed(
        &mut self,
        source: Source,
        pixels: &[u8],
        elapsed: impl Fn() -> u32,
    ) -> Option<Reading> {
        let (frame, rim) = self.extract(source, pixels, &elapsed)?;
        let result = self.update(&frame, super::FRAME_BUDGET);
        let status = match result.phase {
            Phase::Invalid => 0,
            Phase::Late => 1,
            Phase::NoBoundary => 2,
            Phase::Changed => 3,
            Phase::Observing => 4,
            Phase::Partial => 5,
            Phase::Estimates => 6,
        };
        let masks = result.overlay();
        let [a, b, c, r] = result.shares().map(u32::from);
        let [greedy, best, chosen] = result.costs().map(|n| n.unwrap_or_default());
        let stats = [
            result.pitch_tenths.into(),
            result.sample_rows as u32,
            result.estimates() as u32,
            result.candidates() as u32,
            result.compared().into(),
            a,
            b,
            c,
            r,
            elapsed(),
            result.tracked as u32,
            result.capped().into(),
            greedy,
            best,
            chosen,
            result.sectors() as u32,
            frame.cost as u32,
            result.routes.reason as u32,
        ];
        let rows = if status < 3 {
            [[0; 4]; 16]
        } else {
            std::array::from_fn(|i| [rim[i], masks[i][0], masks[i][1], masks[i][2]])
        };
        Some(Reading {
            status,
            stats,
            rows,
        })
    }

    /// Analyze the exact same loaned pixels as the other readers. The
    /// baseline FS01 packet stays unchanged for callers that only sample.
    pub fn forecast(
        &mut self,
        source: Source,
        pixels: &[u8],
        capacity: impl FnOnce(&super::Evidence) -> Option<u16>,
    ) -> Option<(super::Evidence, Option<super::outlook::Outlook>)> {
        let (frame, _) = self.read_frame(source, pixels)?;
        Some(self.forecast_inventory(&frame, None, capacity))
    }

    // The local reader also needs the rim and the original inventory rails.
    // Loan the measured frame to the forecast without sampling either twice.
    pub(crate) fn read_frame(
        &mut self,
        source: Source,
        pixels: &[u8],
    ) -> Option<(Frame, [u32; 16])> {
        let start = Instant::now();
        self.extract(source, pixels, || {
            start.elapsed().as_micros().min(u32::MAX as u128) as u32
        })
    }

    pub(crate) fn forecast_inventory(
        &mut self,
        frame: &Frame,
        solo: Option<[u16; 2]>,
        capacity: impl FnOnce(&super::Evidence) -> Option<u16>,
    ) -> (super::Evidence, Option<super::outlook::Outlook>) {
        self.assess_inventory(frame, super::FRAME_BUDGET, solo, capacity)
    }

    fn extract(
        &mut self,
        source: Source,
        pixels: &[u8],
        elapsed: impl Fn() -> u32,
    ) -> Option<(Frame, [u32; 16])> {
        if source.len_bgra() != Some(pixels.len()) {
            self.reset(Phase::Invalid);
            return None;
        }
        let scaled;
        let img = if source.w == WIDTH && source.h == HEIGHT {
            pixels
        } else {
            scaled = normal(pixels, source.w, source.h);
            &scaled
        };
        let mut rim = [0; 16];
        let (sites, edge, rows, cols) = silhouette::entries(img, &mut rim);
        let (cells, rails) = pack(img);
        let frame = Frame {
            w: source.w as u64,
            h: source.h as u64,
            seq: source.seq,
            epoch: source.epoch,
            stamp: source.stamp,
            age: source.age,
            cost: u64::from(elapsed()),
            rows: rows as u64,
            cols: cols as u64,
            cells,
            rails,
            edge,
            sites,
        };
        Some((frame, rim))
    }
}
#[cfg(test)]
mod strip_test {
    use super::super::ruler::Ruler;
    use super::*;
    #[test]
    fn strip_matches_whole_frame_projection_at_three_sizes() {
        for (w, h) in [(480, 270), (882, 496), (960, 540)] {
            let mut p = vec![0u8; w * h * 4];
            for x in (100..580).step_by(60) {
                for y in 468 * h / HEIGHT..528 * h / HEIGHT {
                    let i = 4 * (y * w + x * w / WIDTH);
                    p[i..i + 8].fill(210);
                }
            }
            let source = Source {
                w,
                h,
                seq: 1,
                epoch: 1,
                stamp: 1,
                age: 0,
            };
            let (frame, _) = Observer::default().read_frame(source, &p).unwrap();
            assert!(frame.rails.len() >= 7);
            assert_eq!(rails(&p, w, h), frame.rails);
            let full = Ruler::from_rails(&frame.rails).unwrap();
            assert_eq!(source.read_bar(&p), Some(full));
        }
    }
}
