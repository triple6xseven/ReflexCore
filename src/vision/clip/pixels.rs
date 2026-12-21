//! Fixed RGB(A) center crop. The source adapter has already decoded and
//! authorized the byte buffer. This function accepts neither a path nor a URL.
pub(crate) struct Pixels(pub(super) Vec<f32>);

impl Pixels {
    pub(crate) fn center_rgb(width: u32, height: u32, alpha: bool, bytes: &[u8]) -> Option<Self> {
        if width == 0
            || height == 0
            || width > 8192
            || height > 8192
            || width * height > 3840 * 2160
        {
            return None;
        }
        const SIDE: usize = 224;
        const MEAN: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
        const STD: [f32; 3] = [0.26862954, 0.26130258, 0.27577711];
        let (w, h) = (width as usize, height as usize);
        let stride = 3 + usize::from(alpha);
        if bytes.len() != w * h * stride {
            return None;
        }
        let size = w.min(h);
        let (x0, y0) = ((w - size) / 2, (h - size) / 2);
        let span = |i: usize, base: usize| {
            let start = base + i * size / SIDE;
            start..(base + (i + 1) * size / SIDE).max(start + 1)
        };
        let mut result = vec![0.; 3 * SIDE * SIDE];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let mut sum = [0u64; 3];
                let mut count = 0u64;
                for sy in span(y, y0) {
                    for sx in span(x, x0) {
                        let at = (sy * w + sx) * stride;
                        let p = &bytes[at..at + stride];
                        let a = if alpha { u64::from(p[3]) } else { 255 };
                        for c in 0..3 {
                            sum[c] += u64::from(p[c]) * a + 255 * (255 - a);
                        }
                        count += 1;
                    }
                }
                for c in 0..3 {
                    let f = sum[c] as f32 / (count * 255 * 255) as f32;
                    result[c * SIDE * SIDE + y * SIDE + x] = (f - MEAN[c]) / STD[c];
                }
            }
        }
        Some(Self(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_crop_has_bounded_channels_and_composites_alpha_on_white() {
        let middle = Pixels::center_rgb(3, 1, false, &[0, 255, 0, 255, 0, 0, 0, 0, 255]).unwrap();
        let red = Pixels::center_rgb(1, 1, true, &[255, 0, 0, 255]).unwrap();
        let white = Pixels::center_rgb(1, 1, false, &[255, 255, 255]).unwrap();
        let clear = Pixels::center_rgb(1, 1, true, &[0, 0, 0, 0]).unwrap();
        assert_eq!(middle.0.len(), 3 * 224 * 224);
        assert!(middle.0 == red.0 && white.0 == clear.0 && clear.0 != red.0);
        for (w, h) in [
            (0, 1),
            (u32::MAX, u32::MAX),
            (8193, 1),
            (3841, 2160),
            (2, 2),
        ] {
            assert!(Pixels::center_rgb(w, h, false, &[0; 3]).is_none());
        }
    }
}
