//! Small, read-only recognizer for a single isolated bright counter.
//! The calling detector owns the region. This reader cannot act on it.
use super::dense;

const NX: usize = 8;
const NY: usize = 12;
pub(super) const N: usize = NX * NY + 1;
pub(super) const H: usize = 40;
pub(super) const C: usize = 13;
pub(super) const ALPHABET: &[u8] = b"0123456789x%?";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Box2 {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

pub(super) struct Net {
    pub kernel: [[f32; N]; H],
    pub offset: [f32; H],
    pub head: [[f32; H]; C],
    pub bias: [f32; C],
}
impl Net {
    fn glyph(&self, x: [f32; N]) -> Option<(u8, f32)> {
        let (_, scores) = dense::forward(&self.kernel, &self.offset, &self.head, &self.bias, x);
        let i = (0..C).max_by(|&a, &b| scores[a].total_cmp(&scores[b]))?;
        let certainty = 1.0 / scores.iter().map(|s| (s - scores[i]).exp()).sum::<f32>();
        if i >= C - 1 || !certainty.is_finite() {
            return None;
        }
        Some((ALPHABET[i], certainty))
    }
}
pub(super) struct Patch<'a> {
    pub w: usize,
    pub h: usize,
    pub bytes: &'a [u8],
}
impl Patch<'_> {
    fn pixel(&self, x: usize, y: usize) -> u8 {
        self.bytes[y * self.w + x]
    }
    pub fn bounds(&self, l: usize, r: usize, cut: u8) -> Option<Box2> {
        if self.w > 128
            || self.h > 64
            || self.w * self.h != self.bytes.len()
            || l >= r
            || r > self.w
        {
            return None;
        }
        let mut b = Box2 {
            left: r,
            top: self.h,
            right: 0,
            bottom: 0,
        };
        for y in 0..self.h {
            for x in l..r {
                if self.pixel(x, y) >= cut {
                    b.left = b.left.min(x);
                    b.right = b.right.max(x + 1);
                    b.top = b.top.min(y);
                    b.bottom = b.bottom.max(y + 1);
                }
            }
        }
        (b.bottom > b.top + 3 && b.right > b.left).then_some(b)
    }
    pub fn vector(&self, b: Box2) -> [f32; N] {
        let width = b.right - b.left;
        let height = b.bottom - b.top;
        let mut feature = [0.0; N];
        // Integrate the exact overlap with every normalized bin. A thin
        // downstroke still contributes when crossing a bin boundary.
        for y in 0..height {
            let y0 = NY * y;
            let y1 = y0 + NY;
            for x in 0..width {
                let x0 = NX * x;
                let x1 = x0 + NX;
                let v = self.pixel(x + b.left, y + b.top);
                for i in y0 / height..=(y1 - 1) / height {
                    let h = y1.min((i + 1) * height) - y0.max(i * height);
                    for j in x0 / width..=(x1 - 1) / width {
                        let w = x1.min((j + 1) * width) - x0.max(j * width);
                        feature[i * NX + j] += (h * w * v as usize) as f32;
                    }
                }
            }
        }
        for f in &mut feature[..NX * NY] {
            *f = *f / (255 * width * height) as f32 - 0.5;
        }
        feature[N - 1] = width as f32 / height as f32 - 0.64;
        feature
    }
    fn segment(&self, net: &Net, cut: u8) -> Option<(String, Box2, f32)> {
        let area = self.bounds(0, self.w, cut)?;
        if area.left == 0 || area.top == 0 || area.right == self.w || area.bottom == self.h {
            return None;
        }
        let mut start = None;
        let mut result = String::new();
        let mut min = 1f32;
        let mut last = area.left;
        for x in area.left..=area.right {
            let marked = x < area.right && (area.top..area.bottom).any(|y| self.pixel(x, y) >= cut);
            if marked {
                if start.is_none() {
                    if (x - last) * 3 > (area.bottom - area.top).max(10) {
                        return None;
                    }
                    start = Some(x);
                }
            } else if let Some(left) = start.take() {
                if result.len() >= 4 {
                    return None;
                }
                let b = self.bounds(left, x, cut)?;
                if (b.bottom - b.top) * 2 < area.bottom - area.top {
                    return None;
                }
                let (c, score) = net.glyph(self.vector(b))?;
                result.push(c as char);
                min = min.min(score);
                last = x;
            }
        }
        let (digits, limit, low) = if let Some(d) = result.strip_prefix('x') {
            (d, 999u16, 1)
        } else {
            (result.strip_suffix('%')?, 100u16, 0)
        };
        if digits.is_empty()
            || digits.len() > 1 && digits.starts_with('0')
            || !digits.bytes().all(|d| d.is_ascii_digit())
            || !(low..=limit).contains(&digits.parse().ok()?)
        {
            return None;
        }
        Some((result, area, min))
    }
    pub fn candidate(&self, net: &Net) -> Option<(String, Box2, f32)> {
        let mut matches = 0;
        let mut best: Option<(String, Box2, f32)> = None;
        for cut in [128, 165, 196, 98] {
            if let Some(r) = self.segment(net, cut) {
                if r.2 < 0.70 {
                    continue;
                }
                if let Some(b) = best.as_ref() {
                    if b.0 != r.0 {
                        return None;
                    }
                }
                matches += 1;
                if best.as_ref().is_none_or(|b| r.2 > b.2) {
                    best = Some(r)
                }
            }
        }
        best.filter(|s| matches >= 2 && s.2 >= 0.97)
    }
}
