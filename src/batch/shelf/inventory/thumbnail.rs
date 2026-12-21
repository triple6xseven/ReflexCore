//! Explicit, ephemeral preview. Only bounded premultiplied pixels leave this
//! child. No path, owner capability, original bytes or metadata is returned.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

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

fn decode(ext: &str, bytes: Vec<u8>) -> Checked<Image> {
    match ext {
        "webp" => Image::decode(bytes, WebpUse::Preview).map_err(preview_error),
        "png" => png_image(&bytes),
        "jpg" | "jpeg" => {
            let (width, height, pixels) =
                media::decode_jpeg(&bytes, None).map_err(preview_error)?;
            Ok(Image {
                width,
                height,
                alpha: false,
                pixels,
            })
        }
        _ => Err(UNSUPPORTED),
    }
}

// Reuse the same bounded decoders. Center-crop and average source regions
// onto white before CLIP normalization. No thumbnail travels over IPC.
pub(crate) fn subject_pixels(
    ext: &str,
    data: Vec<u8>,
    width: u32,
    height: u32,
) -> Checked<Vec<f32>> {
    const SIDE: usize = 224;
    const MEAN: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
    const STD: [f32; 3] = [0.26862954, 0.26130258, 0.27577711];
    if !media::valid_dimensions(width, height) {
        return Err(UNSUPPORTED);
    }
    let image = decode(ext, data)?;
    let (w, h) = (width as usize, height as usize);
    let stride = 3 + usize::from(image.alpha);
    if image.width != width || image.height != height || image.pixels.len() != w * h * stride {
        return Err(UNSUPPORTED);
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
                    let p = &image.pixels[at..at + stride];
                    let a = if image.alpha { u64::from(p[3]) } else { 255 };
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
    Ok(result)
}

// Average whole source regions in premultiplied space. A fully transparent
// pixel cannot bleed color into a neighboring opaque pixel.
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

pub(super) fn frame(
    output: &Path,
    stamp: &Stamp,
    digest: &str,
    file: &mut File,
    bounds: (usize, usize),
) -> Checked<serde_json::Value> {
    let suffix = output
        .extension()
        .and_then(|v| v.to_str())
        .ok_or(UNSUPPORTED)?
        .to_ascii_lowercase();
    if !matches!(suffix.as_str(), "png" | "webp" | "jpg" | "jpeg") {
        return Err(UNSUPPORTED);
    }
    let mut bytes = Vec::with_capacity(stamp.bytes as usize);
    (&mut *file)
        .take(stamp.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNAVAILABLE)?;
    if bytes.len() as u64 != stamp.bytes
        || format!("{:x}", Sha256::digest(&bytes)) != digest
        || Stamp::capture(file).as_ref() != Some(stamp)
    {
        return Err(UNAVAILABLE);
    }
    let image = decode(&suffix, bytes)?;
    let (width, height, pixels) = scale(&image, bounds)?;
    if Stamp::capture(file).as_ref() != Some(stamp) {
        return Err(UNAVAILABLE);
    }
    Ok(json!({
        "status":"preview","width":width,"height":height,
        "source_width":image.width,"source_height":image.height,"pbgra":STANDARD.encode(pixels)
    }))
}

pub(super) fn render(selected: Selected) -> Checked<Vec<u8>> {
    let r = &selected.receipt;
    let (_parent, mut file) = r.pin().ok_or(UNAVAILABLE)?;
    let mut preview = frame(
        &r.output,
        &r.stamp,
        &r.sha256,
        &mut file,
        (MAX_WIDTH, MAX_HEIGHT),
    )?;
    preview["id"] = json!(selected.key.id);
    preview["item"] = json!(selected.key.item);
    preview["revision"] = json!(selected.key.revision);
    preview["expires_utc_ms"] = json!(r.expires);
    let data = serde_json::to_vec(&preview).map_err(|_| UNAVAILABLE)?;
    if data.len() > 160 * 1024 || Stamp::capture(&file).as_ref() != Some(&r.stamp) {
        return Err(UNAVAILABLE);
    }
    selected.while_current(|| Ok(data)).map_err(|_| "conflict")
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
}
