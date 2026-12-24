use std::io::Cursor;
type Checked<T> = Result<T, &'static str>;
mod neural_runtime {
pub struct Headroom{pub available:usize,pub commit:usize}
pub fn local_resource_headroom()->Result<Headroom,()> { panic!("native resource sampling not used for small fixtures") }
}
mod media {
use crate::{neural_runtime, Checked};
const PIXEL_LIMIT: u32=3840*2160;
const LEGACY_PIXELS:u32=8_000_000;
const INVALID:&str="INVALID";
pub(crate) const MEMORY: &str =
    "Not enough memory to verify this image. Free memory and try again.";

// Bound both axes before multiplication. This is the codec limit, not a
// grant. Page watches also enforce the ceiling approved for that document.
pub(crate) fn valid_dimensions(w: u32, h: u32) -> bool {
    (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= PIXEL_LIMIT
}

fn room_for_uhd(available: usize, commit: usize) -> bool {
    // Allow 256 MiB for the in-flight codec, input and intermediate planes
    // and leave another 256 MiB for other work. Sampling is not a reservation.
    available.min(commit) >= 512 * 1024 * 1024
}

pub(crate) fn check_decode_budget(w: u32, h: u32) -> Checked<()> {
    if !valid_dimensions(w, h) {
        return Err(INVALID);
    }
    if w * h > LEGACY_PIXELS {
        let room = crate::neural_runtime::local_resource_headroom().map_err(|_| MEMORY)?;
        if !room_for_uhd(room.available, room.commit) {
            return Err(MEMORY);
        }
    }
    Ok(())
}

// All output here is normalized to at most RGBA8. Bound the codec's
// requested byte count independently of its compressed input size.
pub(crate) fn image_buffer(w: u32, h: u32, count: Option<usize>) -> Checked<Vec<u8>> {
    if !valid_dimensions(w, h) {
        return Err(INVALID);
    }
    let len = count
        .filter(|&n| (1..=(w * h * 4) as usize).contains(&n))
        .ok_or(INVALID)?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| MEMORY)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

}
struct Image {
    width: u32,
    height: u32,
    alpha: bool,
    pixels: Vec<u8>,
}
const UNSUPPORTED: &str = "unsupported";
const MAX_WIDTH: usize = 224;
const MAX_HEIGHT: usize = 160;

fn preview_error(reason: &'static str) -> &'static str {
    if reason == media::MEMORY {
        "memory"
    } else {
        UNSUPPORTED
    }
}

fn png_image(bytes: &[u8]) -> Checked<Image> {
    let mut input = Cursor::new(bytes);
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    let mut decoder = png::Decoder::new_with_options(&mut input, options);
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let head = decoder.read_header_info().map_err(|_| UNSUPPORTED)?;
    media::check_decode_budget(head.width, head.height).map_err(preview_error)?;
    let mut reader = decoder.read_info().map_err(|_| UNSUPPORTED)?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if info.animation_control.is_some() || info.frame_control.is_some() {
        return Err(UNSUPPORTED);
    }
    let mut pixels =
        media::image_buffer(width, height, reader.output_buffer_size()).map_err(preview_error)?;
    let count = pixels.len();
    let frame = reader.next_frame(&mut pixels).map_err(|_| UNSUPPORTED)?;
    reader.finish().map_err(|_| UNSUPPORTED)?;
    // The remaining chunks may reveal a frame control that was not
    // present when the first IDAT frame was decoded.
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err(UNSUPPORTED);
    }
    drop(reader);
    if input.position() != bytes.len() as u64
        || (width, height) != (frame.width, frame.height)
        || frame.bit_depth != png::BitDepth::Eight
        || frame.buffer_size() != count
    {
        return Err(UNSUPPORTED);
    }
    let alpha = matches!(
        frame.color_type,
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha
    );
    if matches!(
        frame.color_type,
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha
    ) {
        let n = width as usize * height as usize;
        let stride = 3 + usize::from(alpha);
        if count != n * (1 + usize::from(alpha)) {
            return Err(UNSUPPORTED);
        }
        pixels
            .try_reserve_exact(n * stride - count)
            .map_err(|_| "memory")?;
        pixels.resize(n * stride, 0);
        for i in (0..n).rev() {
            let at = i * (1 + usize::from(alpha));
            let gray = pixels[at];
            if alpha {
                pixels[i * stride + 3] = pixels[at + 1];
            }
            pixels[i * stride..i * stride + 3].fill(gray);
        }
    }
    Ok(Image {
        width,
        height,
        alpha,
        pixels,
    })
}

fn scale(image: &Image, bounds: (usize, usize)) -> Checked<(usize, usize, Vec<u8>)> {
    let (max_width, max_height) = bounds;
    let (w, h) = (image.width as usize, image.height as usize);
    let channels = 3 + usize::from(image.alpha);
    if !media::valid_dimensions(image.width, image.height) || image.pixels.len() != w * h * channels
    {
        return Err(UNSUPPORTED);
    }
    let (tw, th) = if w <= max_width && h <= max_height {
        (w, h)
    } else if w * max_height >= h * max_width {
        (max_width, (h * max_width + w / 2) / w)
    } else {
        ((w * max_height + h / 2) / h, max_height)
    };
    let (tw, th) = (tw.max(1), th.max(1));
    let mut result = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let (top, bottom) = (y * h / th, (y + 1) * h / th);
        for x in 0..tw {
            let (left, right) = (x * w / tw, (x + 1) * w / tw);
            let mut sum = [0u64; 4];
            for row in top..bottom {
                let pixels =
                    &image.pixels[(row * w + left) * channels..(row * w + right) * channels];
                for p in pixels.chunks_exact(channels) {
                    let a = if image.alpha { u64::from(p[3]) } else { 255 };
                    for c in 0..3 {
                        sum[c] += u64::from(p[2 - c]) * a;
                    }
                    sum[3] += 255 * a;
                }
            }
            let divisor = 255 * ((bottom - top) * (right - left)) as u64;
            result.extend(sum.map(|v| ((v + divisor / 2) / divisor) as u8));
        }
    }
    Ok((tw, th, result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_premultiplied_samples() {
        let pair = [255, 0, 0, 0, 0, 50, 200, 255];
        let image = Image {
            width: 448,
            height: 1,
            alpha: true,
            pixels: pair.repeat(224),
        };
        let shelf = (MAX_WIDTH, MAX_HEIGHT);
        let (w, h, p) = scale(&image, shelf).unwrap();
        assert_eq!((w, h), (224, 1));
        assert_eq!(p, [100, 25, 0, 128].repeat(224));
        let tall = Image {
            width: 1,
            height: 8192,
            alpha: false,
            pixels: [1, 2, 3].repeat(8192),
        };
        assert_eq!(
            scale(&tall, shelf).unwrap(),
            (1, 160, [3, 2, 1, 255].repeat(160))
        );
        assert_eq!(
            scale(&tall, (96, 64)).unwrap(),
            (1, 64, [3, 2, 1, 255].repeat(64))
        );
        assert!(scale(
            &Image {
                width: 1,
                height: 1,
                alpha: false,
                pixels: vec![]
            },
            shelf
        )
        .is_err());
    }

    #[test]
    fn png_preview_rejects_animation_control_discovered_only_after_idat() {
        for late_frame in [false, true] {
            let mut bytes = vec![];
            let mut writer = png::Encoder::new(&mut bytes, 1, 1).write_header().unwrap();
            writer.write_image_data(&[127]).unwrap();
            if late_frame {
                let mut control = [0; 26];
                control[7] = 1; // frame width
                control[11] = 1; // frame height
                control[21] = 1; // delay numerator
                control[23] = 30; // delay denominator
                writer.write_chunk(png::chunk::fcTL, &control).unwrap();
                // Sequence 1 and a complete zlib stream for one gray pixel.
                writer
                    .write_chunk(
                        png::chunk::fdAT,
                        &[0, 0, 0, 1, 0x78, 0x9c, 0x63, 0x90, 0x07, 0, 0, 0x21, 0, 0x20],
                    )
                    .unwrap();
            }
            writer.finish().unwrap();
            let preview = png_image(&bytes);
            if late_frame {
                assert_eq!(preview.err(), Some(UNSUPPORTED));
            } else {
                let image = preview.unwrap();
                assert_eq!((image.width, image.height, image.alpha), (1, 1, false));
                assert_eq!(image.pixels, [127, 127, 127]);
                assert_eq!(
                    scale(&image, (96, 64)).unwrap(),
                    (1, 1, vec![127, 127, 127, 255])
                );
            }
        }
        // A legal APNG was already rejected at admission to the decoder.
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_animated(1, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[127]).unwrap();
        writer.finish().unwrap();
        assert_eq!(png_image(&bytes).err(), Some(UNSUPPORTED));
    }
}
