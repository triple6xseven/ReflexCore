//! General Gray8 conversion for the bounded OCR raster. No recognizer or provider state.
use super::Geometry;

// A single Gray8 plane keeps the enlarged raster bounded. For light text,
// suppress saturated backgrounds and soften the boundary of each glyph.
// The filter reads a rolling three-row window, never a cloned bitmap.
pub(super) fn prepare(src: &[u8], size: Geometry, factor: u32, light: bool) -> Vec<u8> {
    // scale() admits factors 1..=3. Dispatch once instead of a conditional
    // and variable slice length for every input pixel.
    match (factor, light) {
        (1, false) => prepare_impl::<1, false>(src, size),
        (1, true) => prepare_impl::<1, true>(src, size),
        (2, false) => prepare_impl::<2, false>(src, size),
        (2, true) => prepare_impl::<2, true>(src, size),
        (3, false) => prepare_impl::<3, false>(src, size),
        (3, true) => prepare_impl::<3, true>(src, size),
        _ => unreachable!("OCR scale must be 1..=3"),
    }
}

// Only 766 possible sums. The exact integer contrast mapping is fixed.
const fn light_table() -> [u8; 766] {
    let mut table = [0; 766];
    let mut i = 0;
    while i < table.len() {
        let v = 8 * (i as i32 / 3 - 198) + 128;
        table[i] = if v < 0 { 255 } else if v > 255 { 0 } else { (255 - v) as u8 };
        i += 1;
    }
    table
}
static LIGHT_TABLE: [u8; 766] = light_table();

fn prepare_impl<const FACTOR: usize, const LIGHT: bool>(src: &[u8], size: Geometry) -> Vec<u8> {
    let row = size.width as usize * 4;
    let stride = size.width as usize * FACTOR;
    let capacity = stride * size.height as usize * FACTOR;
    let mut dst = Vec::with_capacity(capacity);
    for line in src.chunks_exact(row) {
        for p in line.chunks_exact(4) {
            let b = i32::from(p[0]);
            let g = i32::from(p[1]);
            let r = i32::from(p[2]);
            let v = if LIGHT {
                let sum = 2 * b.min(g).min(r) + b.max(g).max(r);
                i32::from(LIGHT_TABLE[sum as usize])
            } else {
                (29 * b + 150 * g + 77 * r + 128) >> 8
            };
            dst.extend_from_slice(&[v as u8; FACTOR]);
        }
        for _ in 1..FACTOR {
            dst.extend_from_within(dst.len() - stride..);
        }
    }
    if LIGHT && stride > 2 && capacity > 2 * stride {
        let mut previous = dst[..stride].to_vec();
        for start in (stride..capacity - stride).step_by(stride) {
            let mut left = dst[start];
            for x in 1..stride - 1 {
                let i = start + x;
                let v = dst[i];
                let neighbor = left.max(dst[i + 1]).max(previous[x]).max(dst[i + stride]);
                previous[x] = v;
                left = v;
                dst[i] = ((u16::from(neighbor) + u16::from(v)) / 2) as u8;
            }
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent dense formulation: convert each output pixel via its input
    // coordinate, then smooth only interior pixels from the unsmoothed plane.
    fn reference(src: &[u8], size: Geometry, factor: u32, light: bool) -> Vec<u8> {
        let stride = size.width as usize * factor as usize;
        let height = size.height as usize * factor as usize;
        let mut raw = Vec::new();
        for y in 0..height {
            for x in 0..stride {
                let offset = 4 * (y / factor as usize * size.width as usize + x / factor as usize);
                let p = &src[offset..offset+3];
                let value = if light {
                    let lo = i32::from(*p.iter().min().unwrap());
                    let hi = i32::from(*p.iter().max().unwrap());
                    255 - (8 * ((2 * lo + hi) / 3 - 198) + 128).clamp(0,255)
                } else {
                    (29 * i32::from(p[0]) + 150 * i32::from(p[1]) + 77 * i32::from(p[2]) + 128) >> 8
                };
                raw.push(value as u8);
            }
        }
        let mut output = raw.clone();
        if light && stride > 2 && height > 2 {
            for y in 1..height-1 {
                for x in 1..stride-1 {
                    let i = y * stride + x;
                    let peak = [raw[i-1],raw[i+1],raw[i-stride],raw[i+stride]].into_iter().max().unwrap();
                    output[i] = ((u16::from(peak) + u16::from(raw[i])) / 2) as u8;
                }
            }
        }
        output
    }

    #[test]
    fn every_scale_and_mode_matches_independent_reference() {
        let mut seed = 0x1234_5678u32;
        for (width,height) in [(1,1),(1,3),(2,1),(2,5),(11,3),(37,19),(320,240)] {
            let size = Geometry { width, height };
            let raw: Vec<u8> = (0..width*height*4).map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            }).collect();
            for factor in 1..=3 {
                for light in [false,true] {
                    let got = prepare(&raw,size,factor,light);
                    assert_eq!(got.len(),(width*height*factor*factor) as usize);
                    assert_eq!(got,reference(&raw,size,factor,light),"{width}x{height}, {factor}, {light}");
                }
            }
        }
    }

    #[test]
    fn light_contrast_table_matches_every_possible_sum() {
        for sum in 0..=765usize {
            let intensity = sum as i32 / 3;
            let expected = 255 - (8 * (intensity - 198) + 128).clamp(0, 255);
            assert_eq!(LIGHT_TABLE[sum], expected as u8, "sum {sum}");
        }

        // Every possible gray intensity, including both clipping boundaries.
        // RGB permutations and unrelated alpha must retain their exact output.
        let mut pixels = Vec::new();
        for v in 0..=255u8 {
            for p in [[v, v, v, 0], [v, 255, 0, 1], [0, v, 255, 127],
                      [255, 0, v, 254], [v, 0, 255, 255]] {
                pixels.extend_from_slice(&p);
            }
        }
        let size = Geometry { width: (pixels.len() / 4) as u32, height: 1 };
        for factor in 1..=3 {
            assert_eq!(prepare(&pixels, size, factor, true), reference(&pixels, size, factor, true));
        }
    }

    #[test]
    fn threshold_saturated_channels_and_alpha_are_exact() {
        let mut pixels = Vec::new();
        for intensity in 182u8..=214 { pixels.extend_from_slice(&[intensity,intensity,intensity, intensity.wrapping_mul(3)]); }
        for rgb in [[0,0,255],[0,255,0],[255,0,0],[255,255,255],[0,0,0],[181,214,199],[214,181,199]] {
            pixels.extend_from_slice(&[rgb[0],rgb[1],rgb[2],0]);
        }
        let size = Geometry {width: (pixels.len()/4) as u32, height: 1};
        let mut different_alpha = pixels.clone();
        for p in different_alpha.chunks_exact_mut(4) { p[3] = 255-p[3]; }
        for factor in 1..=3 {
            for light in [false,true] {
                let expected = reference(&pixels,size,factor,light);
                assert_eq!(prepare(&pixels,size,factor,light),expected);
                assert_eq!(prepare(&different_alpha,size,factor,light),expected);
            }
        }
    }
}
