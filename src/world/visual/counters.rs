//! Compact, read-only OCR for small bright counters. A changing field is
//! located and read again from the current pixels. No cached values,
//! application vocabulary, fixed HUD positions or input capabilities.
use super::{Geometry, Label, MAX_LABELS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Region {
    x: usize,
    y: usize,
    r: usize,
    b: usize,
    n: usize,
}
impl Region {
    fn width(&self) -> usize {
        self.r - self.x
    }
    fn height(&self) -> usize {
        self.b - self.y
    }
    fn join(mut self, z: Self) -> Self {
        self.x = self.x.min(z.x);
        self.y = self.y.min(z.y);
        self.r = self.r.max(z.r);
        self.b = self.b.max(z.b);
        self.n += z.n;
        self
    }
}
const GAP: usize = 4;

fn regions(pixels: &[u8], w: usize, h: usize) -> Option<(Vec<Region>, Vec<u8>)> {
    if !(1..=1280).contains(&w) || !(1..=2160).contains(&h) || w * h * 4 != pixels.len() {
        return None;
    }
    let gray: Vec<_> = pixels
        .chunks_exact(4)
        .map(|p| {
            let min = p[0].min(p[1]).min(p[2]);
            let max = p[0].max(p[1]).max(p[2]);
            min + (max - min) / 4
        })
        .collect();

    let mut live: Vec<Region> = Vec::new();
    let mut out = Vec::new();
    let mut checks = 0usize;
    for (y, r) in gray.chunks_exact(w).enumerate() {
        let mut x = 0;
        while x < w {
            if r[x] < 198 {
                x += 1;
                continue;
            }
            let mut a = Region {
                x,
                y,
                r: x + 1,
                b: y + 1,
                n: 1,
            };
            x += 1;
            while x < w && r[x] >= 198 {
                x += 1;
                a.r = x;
                a.n += 1
            }
            checks += live.len();
            if checks > 250_000 {
                return None;
            }
            let mut j = 0;
            while j < live.len() {
                let b = live[j];
                if a.x <= b.r + GAP && b.x <= a.r + GAP && y <= b.b + 1 {
                    a = a.join(live.swap_remove(j));
                } else {
                    j += 1
                }
            }
            live.push(a);
            if live.len() > 160 {
                return None;
            }
        }
        live.retain(|a| {
            if a.b + 1 > y && y + 1 != h {
                return true;
            }
            if a.n >= 60
                && (5..=18).contains(&a.height())
                && (12..=86).contains(&a.width())
                && a.width() * 2 >= a.height() * 3
                && a.width() <= a.height() * 4
                && a.n * 4 >= a.height() * a.width()
                && a.n * 10 <= a.height() * a.width() * 9
                && a.x > 1
                && a.y > 1
                && a.r < w - 1
                && a.b < h - 1
            {
                out.push(*a)
            }
            false
        });
        if out.len() > MAX_LABELS {
            return None;
        }
    }
    out.retain(|a| {
        let (mut dark, mut total) = (0, 0);
        for y in a.y - 1..=a.b {
            for x in a.x - 1..=a.r {
                total += 1;
                if gray[y * w + x] < 81 {
                    dark += 1
                }
            }
        }
        dark * 5 >= total
    });
    out.sort_by_key(|a| (a.y, a.x));
    Some((out, gray))
}

// A narrow digit can sit across a gap wider than the join tolerance. Keep
// atlas packing independent of this guard. Dropping cells changes other
// words in Windows OCR, even if their source pixels did not change.
fn detached_stem(gray: &[u8], w: usize, a: &Region) -> bool {
    let margin = a.height() + 1;
    (a.x.saturating_sub(margin)..a.x.saturating_sub(GAP))
        .chain(a.r + GAP..(a.r + margin).min(w))
        .any(|x| (a.y..a.b).filter(|&y| gray[y * w + x] >= 198).count() * 3 >= a.height())
}
#[derive(Default)]
pub(super) struct Page {
    source: Vec<Region>,
    cells: Vec<Region>,
    blocked: Vec<bool>,
}

impl Page {
    pub(super) fn prepare(size: Geometry, pixels: &[u8]) -> Option<(Self, Geometry, Vec<u8>)> {
        let width = size.width as usize;
        let (spots, gray) = regions(pixels, width, size.height as usize)?;
        if spots.is_empty() {
            return Some((Self::default(), size, Vec::new()));
        }
        // One Gray8 request. Normalize the small glyphs to roughly 32 pixels high.
        // The gutter separates OCR cells and never contributes source pixels.

        let border = 19;
        let w = if spots.len() <= 4 { 456 } else { 960 };
        let mut coords = Vec::new();
        let (mut x, mut y, mut line) = (border, border, 0);
        for a in &spots {
            let scale = ((32 + a.height() / 2) / a.height()).clamp(2, 7);
            let (tw, th) = ((a.width() + 2) * scale, (a.height() + 2) * scale);
            if tw + border * 2 > w {
                return None;
            }
            if x + tw + border > w {
                x = border;
                y += line + 2 * border;
                line = 0
            }
            coords.push(Region {
                x,
                y,
                r: x + tw,
                b: y + th,
                n: 0,
            });
            x += tw + 2 * border;
            line = line.max(th);
        }
        let h = y + line + border;
        if w * h > 1_500_000 {
            return None;
        }
        let mut atlas = vec![255u8; w * h];
        for (a, b) in spots.iter().zip(&coords) {
            let scale = b.width() / (a.width() + 2);
            for py in 0..b.height() {
                for px in 0..b.width() {
                    let j = (a.y - 1 + py / scale) * width + a.x - 1 + px / scale;
                    let v = i32::from(gray[j]);
                    let v = {
                        let dx = px % scale;
                        let dy = py % scale;
                        let fx = (2 * dx + 1) as isize - scale as isize;
                        let fy = (2 * dy + 1) as isize - scale as isize;
                        let jx = (j as isize + fx.signum()) as usize;
                        let jy = (j as isize + fy.signum() * width as isize) as usize;
                        let k = (jy as isize + fx.signum()) as usize;
                        let (a, b, c) = (fx.abs() as i32, fy.abs() as i32, 2 * scale as i32);
                        ((v * (c - a) + i32::from(gray[jx]) * a) * (c - b)
                            + (i32::from(gray[jy]) * (c - a) + i32::from(gray[k]) * a) * b)
                            / (c * c)
                    };
                    atlas[(b.y + py) * w + b.x + px] =
                        (255 - (4 * (v - 198) + 128).clamp(0, 255)) as u8;
                }
            }
        }
        Some((
            Self {
                blocked: spots
                    .iter()
                    .map(|a| detached_stem(&gray, width, a))
                    .collect(),
                source: spots,
                cells: coords,
            },
            Geometry {
                width: w as u32,
                height: h as u32,
            },
            atlas,
        ))
    }

    // Keep whole, uniquely grounded tokens. Never join separate fragments,
    // promote a bare digit, or expose the coordinates of the temporary page.
    pub(super) fn project(self, words: Vec<Label>) -> Vec<Label> {
        let mut out = Vec::new();
        for ((src, cell), blocked) in self.source.iter().zip(self.cells).zip(self.blocked) {
            if blocked {
                continue;
            }
            let mut overlap = words.iter().filter(|w| {
                w.left < cell.r as u32
                    && w.right > cell.x as u32
                    && w.top < cell.b as u32
                    && w.bottom > cell.y as u32
            });
            let Some(word) = overlap.next() else { continue };
            let guard = 4;
            if overlap.next().is_some()
                || !eligible(&word.text)
                || word.left + guard < cell.x as u32
                || word.top + guard < cell.y as u32
                || word.right > cell.r as u32 + guard
                || word.bottom > cell.b as u32 + guard
                || (word.right - word.left) * 4 < (cell.width() as u32) * 3
                || (word.bottom - word.top) * 2 < cell.height() as u32
            {
                continue;
            }
            out.push(Label {
                left: src.x as u32,
                top: src.y as u32,
                right: src.r as u32,
                bottom: src.b as u32,
                text: word.text.clone(),
            });
        }
        out
    }
}

pub(super) fn eligible(label: &str) -> bool {
    let (number, percent) = if let Some(n) = label.strip_suffix('%') {
        (n, true)
    } else if let Some(n) = label.strip_prefix(['X', 'x', '×']) {
        (n, false)
    } else {
        return false;
    };
    !number.is_empty()
        && number.len() <= 5
        && number.bytes().all(|b| b.is_ascii_digit())
        && (number.len() == 1 || !number.starts_with('0'))
        && (!percent || number.parse::<u32>().is_ok_and(|v| v <= 100))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw(image: &mut [u8], w: usize, x: usize, y: usize) {
        for j in 0..10 {
            for i in 0..22 {
                if i % 5 < 3 {
                    let k = 4 * ((j + y) * w + i + x);
                    image[k..k + 3].fill(255);
                }
            }
        }
    }

    fn word(cell: Region, text: &str) -> Label {
        Label {
            left: cell.x as u32 + 3,
            top: cell.y as u32 + 4,
            right: cell.r as u32 - 3,
            bottom: cell.b as u32 - 4,
            text: text.to_owned(),
        }
    }

    #[test]
    fn only_explicit_bounded_units_are_candidates() {
        for v in ["100%", "0%", "65%", "X7", "x0", "×1000"] {
            assert!(eligible(v), "{v}");
        }
        for v in [
            "x", "%", "1", "x4%", "1000%", "101%", "-3%", "07%", "x 2", "x123456", "X4O", "½%",
            "×2\n",
        ] {
            assert!(!eligible(v), "{v}");
        }
    }

    #[test]
    fn unpack_only_whole_unambiguous_words_and_discard_empty_regions() {
        let size = Geometry {
            width: 128,
            height: 72,
        };
        let mut pixels = vec![0; 128 * 72 * 4];
        draw(&mut pixels, 128, 2, 2);
        draw(&mut pixels, 128, 104, 60);
        let (page, packed, raster) = Page::prepare(size, &pixels).unwrap();
        assert_eq!(packed.width as usize * packed.height as usize, raster.len());
        assert_eq!(page.cells.len(), 2);
        let mut split = word(page.cells[0], "45%");
        split.right = split.left + 8;
        let words = vec![split, word(page.cells[0], "5%"), word(page.cells[1], "x17")];
        assert_eq!(
            page.project(words),
            vec![Label {
                text: "x17".into(),
                left: 104,
                top: 60,
                right: 126,
                bottom: 70
            }]
        );
        let (page, _, _) = Page::prepare(size, &pixels).unwrap();
        let mut outside = word(page.cells[1], "x10");
        outside.left = 1;
        let mut suffix = word(page.cells[0], "4%");
        suffix.left += 28;
        assert!(page.project(vec![outside, suffix]).is_empty());
        pixels.fill(0);
        let (page, _, data) = Page::prepare(size, &pixels).unwrap();
        assert!(data.is_empty() && page.cells.is_empty());
    }

    #[test]
    fn narrow_digit_followed_by_four_blank_columns_is_not_a_complete_token() {
        let mut pixels = vec![0; 128 * 72 * 4];
        draw(&mut pixels, 128, 5, 6);
        for y in 6..16 {
            pixels[(128 * y + 18) * 4..(128 * y + 27) * 4].fill(0);
        }
        draw(&mut pixels, 128, 22, 6);
        let (page, _, _) = Page::prepare(
            Geometry {
                width: 128,
                height: 72,
            },
            &pixels,
        )
        .unwrap();
        assert_eq!(page.cells.len(), 1);
        let mut prefix = word(page.cells[0], "x1");
        prefix.right = (page.cells[0].x + page.cells[0].width() / 2) as u32;
        assert!(page.project(vec![prefix]).is_empty());
    }

    #[test]
    fn leave_out_a_token_with_a_detached_stem_on_either_side() {
        let size = Geometry {
            width: 128,
            height: 72,
        };
        for x in [17, 52] {
            let mut pixels = vec![0; 128 * 72 * 4];
            draw(&mut pixels, 128, 23, 12);
            for y in 12..22 {
                let i = (128 * y + x) * 4;
                pixels[i..i + 3].fill(255);
            }
            let (page, _, _) = Page::prepare(size, &pixels).unwrap();
            assert_eq!(page.cells.len(), 1);
            let tentative = word(page.cells[0], if x < 23 { "3%" } else { "x1" });
            assert!(page.project(vec![tentative]).is_empty());
        }
    }

    #[test]
    fn ignore_bright_noise_and_bound_fragmented_images() {
        let size = Geometry {
            width: 128,
            height: 72,
        };
        let mut image = vec![120; 128 * 72 * 4];
        draw(&mut image, 128, 22, 18);
        assert!(Page::prepare(size, &image).unwrap().2.is_empty());
        assert!(Page::prepare(size, &image[4..]).is_none());
        let mut dense = vec![0; 960 * 200 * 4];
        for y in (3..165).step_by(19) {
            for x in (4..900).step_by(35) {
                draw(&mut dense, 960, x, y);
            }
        }
        assert!(Page::prepare(
            Geometry {
                width: 960,
                height: 200
            },
            &dense
        )
        .is_none());
    }
}
