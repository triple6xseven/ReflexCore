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

fn png_decoder<R: BufRead + Seek>(input: R) -> png::Decoder<R> {
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    let mut decoder = png::Decoder::new_with_options(input, options);
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    decoder
}

fn png_image(bytes: &[u8]) -> Checked<Image> {
    let mut input = Cursor::new(bytes);
    let mut decoder = png_decoder(&mut input);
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
) -> Checked<crate::vision::clip::Pixels> {
    if !media::valid_dimensions(width, height) {
        return Err(UNSUPPORTED);
    }
    let image = decode(ext, data)?;
    if image.width != width || image.height != height {
        return Err(UNSUPPORTED);
    }
    crate::vision::clip::Pixels::center_rgb(width, height, image.alpha, &image.pixels)
        .ok_or(UNSUPPORTED)
}

fn thumbnail_size(w: usize, h: usize, bounds: (usize, usize)) -> (usize, usize) {
    let (max_width, max_height) = bounds;
    let (tw, th) = if w <= max_width && h <= max_height {
        (w, h)
    } else if w * max_height >= h * max_width {
        (max_width, (h * max_width + w / 2) / w)
    } else {
        ((w * max_height + h / 2) / h, max_height)
    };
    (tw.max(1), th.max(1))
}

// Average whole source regions in premultiplied space. A fully transparent
// pixel cannot bleed color into a neighboring opaque pixel.
fn scale(image: &Image, bounds: (usize, usize)) -> Checked<(usize, usize, Vec<u8>)> {
    let (w, h) = (image.width as usize, image.height as usize);
    let channels = 3 + usize::from(image.alpha);
    if !media::valid_dimensions(image.width, image.height) || image.pixels.len() != w * h * channels
    {
        return Err(UNSUPPORTED);
    }
    let (tw, th) = thumbnail_size(w, h, bounds);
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

// Stream previews for noninterlaced PNGs: only one output row of sums is
// retained. The model's subject decoder and all other codecs are unchanged.
fn png_thumbnail(
    bytes: &[u8],
    bounds: (usize, usize),
) -> Checked<(u32, u32, (usize, usize, Vec<u8>))> {
    let mut input = Cursor::new(bytes);
    let mut decoder = png_decoder(&mut input);
    let head = decoder.read_header_info().map_err(|_| UNSUPPORTED)?;
    if head.interlaced {
        // Adam7 rows are not complete scanlines. Retain the full-frame path,
        // including its single resource-admission check, for those inputs.
        drop(decoder);
        let image = png_image(bytes)?;
        return Ok((image.width, image.height, scale(&image, bounds)?));
    }
    media::check_decode_budget(head.width, head.height).map_err(preview_error)?;
    let mut reader = decoder.read_info().map_err(|_| UNSUPPORTED)?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if info.animation_control.is_some() || info.frame_control.is_some() {
        return Err(UNSUPPORTED);
    }
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight {
        return Err(UNSUPPORTED);
    }
    let (channels, rgb, alpha) = match color {
        png::ColorType::Rgb => (3, [2, 1, 0], None),
        png::ColorType::Rgba => (4, [2, 1, 0], Some(3)),
        png::ColorType::Grayscale => (1, [0, 0, 0], None),
        png::ColorType::GrayscaleAlpha => (2, [0, 0, 0], Some(1)),
        _ => return Err(UNSUPPORTED),
    };
    let (w, h) = (width as usize, height as usize);
    if reader.output_line_size(width) != Some(w * channels)
        || reader.output_buffer_size() != Some(w * h * channels)
    {
        return Err(UNSUPPORTED);
    }
    let (tw, th) = thumbnail_size(w, h, bounds);
    let mut result = Vec::with_capacity(tw * th * 4);
    let mut sums = vec![[0u64; 4]; tw];
    let columns: Vec<_> = (0..tw).map(|x| (x * w / tw, (x + 1) * w / tw)).collect();
    for y in 0..th {
        let (top, bottom) = (y * h / th, (y + 1) * h / th);
        sums.fill([0; 4]);
        for _ in top..bottom {
            let row = reader.next_row().map_err(|_| UNSUPPORTED)?.ok_or(UNSUPPORTED)?;
            let row = row.data();
            if row.len() != w * channels {
                return Err(UNSUPPORTED);
            }
            for (sum, &(left, right)) in sums.iter_mut().zip(&columns) {
                for p in row[left * channels..right * channels].chunks_exact(channels) {
                    let a = alpha.map_or(255, |i| u64::from(p[i]));
                    for c in 0..3 {
                        sum[c] += u64::from(p[rgb[c]]) * a;
                    }
                    sum[3] += 255 * a;
                }
            }
        }
        for (&sum, &(left, right)) in sums.iter().zip(&columns) {
            let divisor = 255 * ((bottom - top) * (right - left)) as u64;
            result.extend(sum.map(|v| ((v + divisor / 2) / divisor) as u8));
        }
    }
    // Exhaust rows before finish() so the decoder completes the image's
    // data stream, not just the subsequent PNG chunks.
    if reader.next_row().map_err(|_| UNSUPPORTED)?.is_some() {
        return Err(UNSUPPORTED);
    }
    reader.finish().map_err(|_| UNSUPPORTED)?;
    drop(reader);
    if input.position() != bytes.len() as u64 {
        return Err(UNSUPPORTED);
    }
    Ok((width, height, (tw, th, result)))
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
    let (source_width, source_height, (width, height, pixels)) = if suffix == "png" {
        let preview = png_thumbnail(&bytes, bounds)?;
        drop(bytes);
        preview
    } else {
        let image = decode(&suffix, bytes)?;
        (image.width, image.height, scale(&image, bounds)?)
    };
    if Stamp::capture(file).as_ref() != Some(stamp) {
        return Err(UNAVAILABLE);
    }
    Ok(json!({
        "status":"preview","width":width,"height":height,
        "source_width":source_width,"source_height":source_height,"pbgra":STANDARD.encode(pixels)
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
    fn encoded_png(
        width: u32,
        height: u32,
        color: png::ColorType,
        depth: png::BitDepth,
        raw: &[u8],
        palette: Option<(Vec<u8>, Vec<u8>)>,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some((colors, transparency)) = palette {
            encoder.set_palette(colors);
            encoder.set_trns(transparency);
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(raw).unwrap();
        writer.finish().unwrap();
        bytes
    }

    fn full_preview(bytes: &[u8], bounds: (usize, usize)) -> Checked<(u32, u32, (usize, usize, Vec<u8>))> {
        let image = png_image(bytes)?;
        Ok((image.width, image.height, scale(&image, bounds)?))
    }

    fn assert_png_parity(bytes: &[u8]) {
        for bounds in [(96, 64), (MAX_WIDTH, MAX_HEIGHT)] {
            assert_eq!(png_thumbnail(bytes, bounds), full_preview(bytes, bounds));
        }
    }

    #[test]
    fn streaming_png_matches_full_frame_for_color_depth_and_geometry() {
        for (w, h) in [(1u32, 1u32), (225, 160), (224, 161), (439, 317), (1, 8192), (8192, 1)] {
            for (color, channels) in [
                (png::ColorType::Rgb, 3), (png::ColorType::Rgba, 4),
                (png::ColorType::Grayscale, 1), (png::ColorType::GrayscaleAlpha, 2),
            ] {
                for depth in [png::BitDepth::Eight, png::BitDepth::Sixteen] {
                    let sample = if depth == png::BitDepth::Eight { 1 } else { 2 };
                    let stride = w as usize * channels * sample;
                    let raw: Vec<u8> = (0..stride * h as usize)
                        .map(|i| ((i * 17 + (i / stride) * 29) % 256) as u8).collect();
                    let bytes = encoded_png(w, h, color, depth, &raw, None);
                    assert!(png_thumbnail(&bytes, (96, 64)).is_ok());
                    assert_png_parity(&bytes);
                }
            }
        }
        for depth in [png::BitDepth::One, png::BitDepth::Two, png::BitDepth::Four, png::BitDepth::Eight] {
            let bits = depth as usize;
            let raw = vec![0b01010101; (7 * bits).div_ceil(8) * 3];
            let palette = (0..3 * (1usize << bits)).map(|i| i as u8).collect();
            let transparency = (0..(1usize << bits)).map(|i| i as u8).collect();
            let bytes = encoded_png(7, 3, png::ColorType::Indexed, depth, &raw, Some((palette, transparency)));
            assert!(png_thumbnail(&bytes, (96, 64)).is_ok());
            assert_png_parity(&bytes);
            let gray = encoded_png(7, 3, png::ColorType::Grayscale, depth, &raw, None);
            assert!(png_thumbnail(&gray, (96, 64)).is_ok());
            assert_png_parity(&gray);
        }
    }

    #[test]
    fn streaming_png_keeps_interlace_and_rejects_existing_invalid_cases() {
        let adam7 = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAUAAAADCAYAAAEsMfVuAAAASUlEQVR4nGNgAIE5DDEMDH4MevUMDG1q9X5tIQxz2prqGdQZxB1KGVz/M6i32f4vbct2YGBwFnZQd9aq93N2/F/qHMEwxznfAQASAhJI+Xs6GQAAAABJRU5ErkJggg==").unwrap();
        assert_eq!(adam7[28], 1); // Adam7 IHDR.
        assert!(png_thumbnail(&adam7, (96, 64)).is_ok());
        assert_png_parity(&adam7);
        for encoded in [
            // Valid PNG chunk CRCs; zlib supplies only one of two declared rows.
            "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGMQ0bD5H5XX1AAADFoDQrT+ZWIAAAAASUVORK5CYII=",
            // Invalid second-row PNG filter.
            "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAGUlEQVR4nGMQ0bD5H5XX1MD6nwEI/jP8BwA1zQZE3CgzAAAAAABJRU5ErkJggg==",
        ] {
            let bytes = STANDARD.decode(encoded).unwrap();
            assert!(full_preview(&bytes, (96, 64)).is_err());
            assert_png_parity(&bytes);
        }
        // Missing final zlib bytes: preserve the pinned decoder's existing verdict.
        let short_zlib = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAF0lEQVR4nGMQ0bD5H5XX1MDwnwEI/jP8BwA1oF6bO5AAAAAASUVORK5CYII=").unwrap();
        assert_png_parity(&short_zlib);
        let valid = encoded_png(2, 2, png::ColorType::Rgba, png::BitDepth::Eight, &[1; 16], None);
        for malformed in [
            [valid.as_slice(), &[1]].concat(),
            [valid.as_slice(), valid.as_slice()].concat(),
            valid[..valid.len() - 12].to_vec(),
            valid[..valid.len() / 2].to_vec(),
        ] {
            assert!(full_preview(&malformed, (96, 64)).is_err());
            assert_png_parity(&malformed);
        }
        let mut crc = valid;
        let at = crc.windows(4).position(|x| x == b"IDAT").unwrap();
        let n = u32::from_be_bytes(crc[at-4..at].try_into().unwrap()) as usize;
        crc[at+4+n] ^= 1;
        assert!(full_preview(&crc, (96, 64)).is_err());
        assert_png_parity(&crc);

        for separate_default in [false, true] {
            let mut animated = Vec::new();
            let mut encoder = png::Encoder::new(&mut animated, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_animated(1, 0).unwrap();
            encoder.set_sep_def_img(separate_default).unwrap();
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[1, 2, 3, 4]).unwrap();
            if separate_default {
                writer.write_image_data(&[4, 3, 2, 1]).unwrap();
            }
            writer.finish().unwrap();
            assert!(full_preview(&animated, (96, 64)).is_err());
            assert_png_parity(&animated);
        }
    }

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
