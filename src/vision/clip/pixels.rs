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
        let columns: [(usize, usize); SIDE] = std::array::from_fn(|x| {
            let r = span(x, x0);
            (r.start * stride, r.end * stride)
        });
        let mut result = vec![0.; 3 * SIDE * SIDE];
        // Dispatch once instead of branching on the pixel format per sample.
        // RGB sums are scaled by 255 after accumulation; all arithmetic
        // remains integer until the original normalization step.
        if alpha {
            Self::sample::<true>(bytes, w * stride, &columns, y0, size, &mut result);
        } else {
            Self::sample::<false>(bytes, w * stride, &columns, y0, size, &mut result);
        }
        Some(Self(result))
    }

    fn sample<const ALPHA: bool>(
        bytes: &[u8],
        row_bytes: usize,
        columns: &[(usize, usize); 224],
        y0: usize,
        size: usize,
        result: &mut [f32],
    ) {
        const SIDE: usize = 224;
        const MEAN: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
        const STD: [f32; 3] = [0.26862954, 0.26130258, 0.27577711];
        let stride = if ALPHA { 4 } else { 3 };
        // At or below the target side every span contains exactly one
        // source pixel (small images may repeat it). Avoid row iterators.
        if size <= SIDE {
            for y in 0..SIDE {
                let row = (y0 + y * size / SIDE) * row_bytes;
                for (x, &(left, right)) in columns.iter().enumerate() {
                    let p = &bytes[row + left..row + right];
                    let a = if ALPHA { u64::from(p[3]) } else { 255 };
                    let white = 255 * (255 - a);
                    for c in 0..3 {
                        let numerator = u64::from(p[c]) * a + white;
                        let f = numerator as f32 / 65025.0;
                        result[c * SIDE * SIDE + y * SIDE + x] = (f - MEAN[c]) / STD[c];
                    }
                }
            }
            return;
        }
        for y in 0..SIDE {
            let start = y0 + y * size / SIDE;
            let end = (y0 + (y + 1) * size / SIDE).max(start + 1);
            for (x, &(left, right)) in columns.iter().enumerate() {
                let mut sum = [0u64; 3];
                for sy in start..end {
                    let row = sy * row_bytes;
                    for p in bytes[row + left..row + right].chunks_exact(stride) {
                        if ALPHA {
                            let a = u64::from(p[3]);
                            let white = 255 * (255 - a);
                            for c in 0..3 {
                                sum[c] += u64::from(p[c]) * a + white;
                            }
                        } else {
                            for c in 0..3 {
                                sum[c] += u64::from(p[c]);
                            }
                        }
                    }
                }
                let count = ((end - start) * ((right - left) / stride)) as u64;
                for c in 0..3 {
                    let numerator = if ALPHA { sum[c] } else { sum[c] * 255 };
                    let f = numerator as f32 / (count * 255 * 255) as f32;
                    result[c * SIDE * SIDE + y * SIDE + x] = (f - MEAN[c]) / STD[c];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Frozen scalar implementation for independent differential checks.
    fn reference(width: u32, height: u32, alpha: bool, bytes: &[u8]) -> Option<Vec<f32>> {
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
        Some(result)
    }

    #[test]
    fn specialized_crop_is_bit_exact_on_rgb_and_rgba() {
        for (w, h) in [
            (1, 1),
            (3, 1),
            (1, 3),
            (96, 64),
            (223, 225),
            (224, 224),
            (225, 227),
            (447, 451),
            (640, 480),
            (1920, 1080),
            (2880, 2880),
            (3840, 2160),
            (2160, 3840),
            (8192, 1012),
        ] {
            for alpha in [false, true] {
                let stride = if alpha { 4 } else { 3 };
                let bytes: Vec<u8> = (0..w as usize * h as usize * stride)
                    .map(|i| ((i * 17 + (i / stride) * 29 + i / 263) % 256) as u8)
                    .collect();
                let expected = reference(w, h, alpha, &bytes).unwrap();
                let actual = Pixels::center_rgb(w, h, alpha, &bytes).unwrap().0;
                assert_eq!(expected.len(), actual.len());
                assert!(
                    expected.iter().zip(&actual).all(|(a, b)| a.to_bits() == b.to_bits()),
                    "{w}x{h}, alpha={alpha}"
                );
                assert!(Pixels::center_rgb(w, h, alpha, &bytes[..bytes.len() - 1]).is_none());
            }
        }
        assert!(Pixels::center_rgb(1, 1, false, &[0; 4]).is_none());
        assert!(Pixels::center_rgb(1, 1, true, &[0; 3]).is_none());
    }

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
