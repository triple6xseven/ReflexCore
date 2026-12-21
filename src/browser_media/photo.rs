//! Match the approved source and destination, then verify the exact downloaded
//! bytes. No transcoding or codec selection by server-supplied filename.
use super::*;
use std::io::Cursor;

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Png,
    Jpeg,
    Webp,
}

impl Format {
    pub(super) fn from_path(path: &Path) -> Checked<Self> {
        let ext = path.extension().and_then(|s| s.to_str()).ok_or(TARGET)?;
        match ext.to_ascii_lowercase().as_str() {
            "png" => Ok(Self::Png),
            "jpg" | "jpeg" => Ok(Self::Jpeg),
            "webp" => Ok(Self::Webp),
            _ => Err(TARGET),
        }
    }

    pub(super) fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }
}

impl Request {
    fn output_format(&self) -> Checked<Format> {
        if !valid_dimensions(self.width, self.height) {
            return Err(INVALID);
        }
        Format::from_path(&self.output)
    }

    pub(super) fn source(&self) -> Checked<(Url, Format)> {
        let (url, format) = source(&self.url)?;
        if self.output_format()? != format {
            return Err(TARGET);
        }
        Ok((url, format))
    }

    // Recovery no longer has the private source URL. The approved output
    // suffix is bound at admission, and the caller has checked identity,
    // length and SHA-256 through the same independent reader.
    pub(super) fn check_image(&self, file: File, stop: &watch::Receiver<()>) -> Checked<()> {
        active(stop)?;
        let decode = match self.output_format()? {
            Format::Png => return check_png(BufReader::new(file), self.width, self.height, stop),
            Format::Jpeg => jpeg,
            Format::Webp => webp,
        };
        let mut bytes = Vec::new();
        file.take(BYTE_LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| WRITE)?;
        if bytes.len() as u64 > BYTE_LIMIT {
            return Err(INVALID);
        }
        active(stop)?;
        decode(&bytes, self.width, self.height)?;
        active(stop)
    }
}

fn jpeg(bytes: &[u8], width: u32, height: u32) -> Checked<()> {
    decode_jpeg(bytes, Some((width, height))).map(|_| ())
}

// Download verification binds the exact dimensions approved in Chrome.
// Shelf derives dimensions only from the selected, reverified file.
pub(crate) fn decode_jpeg(
    bytes: &[u8],
    expected: Option<(u32, u32)>,
) -> Checked<(u32, u32, Vec<u8>)> {
    use zune_jpeg::{zune_core::options::DecoderOptions, JpegDecoder};

    if !bytes.starts_with(&[0xff, 0xd8]) || !bytes.ends_with(&[0xff, 0xd9]) {
        return Err(INVALID);
    }
    let (width, height) = expected.unwrap_or((8192, 8192));
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(width as usize)
        .set_max_height(height as usize)
        .jpeg_set_max_scans(32);
    let mut input = Cursor::new(bytes);
    let mut decoder = JpegDecoder::new_with_options(&mut input, options);
    decoder.decode_headers().map_err(|_| INVALID)?;
    let (w, h) = decoder.dimensions().ok_or(INVALID)?;
    if expected.is_some_and(|(x, y)| (w, h) != (x as usize, y as usize)) {
        return Err(INVALID);
    }
    let (w, h) = (
        u32::try_from(w).map_err(|_| INVALID)?,
        u32::try_from(h).map_err(|_| INVALID)?,
    );
    check_decode_budget(w, h)?;
    let mut pixels = image_buffer(w, h, decoder.output_buffer_size())?;
    decoder.decode_into(&mut pixels).map_err(|_| INVALID)?;
    if input.position() != bytes.len() as u64 {
        return Err(INVALID);
    }
    Ok((w, h, pixels))
}

fn le32(field: &[u8]) -> Checked<u32> {
    Ok(u32::from_le_bytes(field.try_into().map_err(|_| INVALID)?))
}

fn webp(bytes: &[u8], width: u32, height: u32) -> Checked<()> {
    if bytes.len() < 20
        || &bytes[..4] != b"RIFF"
        || le32(&bytes[4..8])? as usize != bytes.len() - 8
        || &bytes[8..12] != b"WEBP"
    {
        return Err(INVALID);
    }

    // The extended header can declare a small canvas over a much larger
    // VP8 image. Bound the actual frame before the codec allocates it.
    let mut chunks = &bytes[12..];
    let mut frame = false;
    while !chunks.is_empty() {
        let (head, rest) = chunks.split_at_checked(8).ok_or(INVALID)?;
        let len = le32(&head[4..])? as usize;
        let (data, rest) = rest.split_at_checked(len).ok_or(INVALID)?;
        chunks = if len % 2 == 0 {
            rest
        } else {
            rest.strip_prefix(&[0]).ok_or(INVALID)?
        };
        let dims = match &head[..4] {
            b"VP8 " if data.len() >= 10 => {
                let size = le32(&data[6..10])?;
                (size & 0x3fff, (size >> 16) & 0x3fff)
            }
            b"VP8L" if data.len() >= 5 => {
                let size = le32(&data[1..5])?;
                (1 + (size & 0x3fff), 1 + ((size >> 14) & 0x3fff))
            }
            b"VP8X" if data.len() == 10 && data[0] & 2 == 0 && !frame => {
                let side = |i| 1 + u32::from_le_bytes([data[i], data[i + 1], data[i + 2], 0]);
                if (side(4), side(7)) != (width, height) {
                    return Err(INVALID);
                }
                continue;
            }
            b"ICCP" | b"ALPH" | b"EXIF" | b"XMP " => continue,
            _ => return Err(INVALID),
        };
        if frame || dims != (width, height) {
            return Err(INVALID);
        }
        frame = true;
    }
    if !frame {
        return Err(INVALID);
    }
    check_decode_budget(width, height)?;
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    decoder.set_memory_limit(64 * 1024 * 1024);
    if decoder.is_animated() || decoder.dimensions() != (width, height) {
        return Err(INVALID);
    }
    let mut pixels = image_buffer(width, height, decoder.output_buffer_size())?;
    decoder.read_image(&mut pixels).map_err(|_| INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uhd_requires_bounded_dimensions_output_and_host_headroom() {
        assert!(valid_dimensions(3840, 2160));
        assert!(valid_dimensions(2160, 3840));
        assert!(valid_dimensions(5120, 1620));
        for (w, h) in [
            (0, 1),
            (8193, 1),
            (3841, 2160),
            (2160, 3841),
            (7680, 4320),
            (u32::MAX, u32::MAX),
        ] {
            assert!(!valid_dimensions(w, h));
            assert!(check_decode_budget(w, h).is_err());
        }
        assert!(image_buffer(1, 1, None).is_err());
        assert!(image_buffer(1, 1, Some(5)).is_err());
        assert!(image_buffer(3840, 2160, Some(usize::MAX)).is_err());
        let threshold = 512 << 20;
        assert!(room_for_uhd(threshold, threshold));
        assert!(!room_for_uhd(threshold - 1, usize::MAX));
        assert!(!room_for_uhd(usize::MAX, threshold - 1));
    }

    #[test]
    fn static_webp_rejects_mismatched_frames_animations_and_incomplete_containers() {
        let mut bytes = vec![];
        image_webp::WebPEncoder::new(&mut bytes)
            .encode(&[35, 40, 45], 1, 1, image_webp::ColorType::Rgb8)
            .unwrap();
        assert!(webp(&bytes, 1, 1).is_ok());
        assert!(jpeg(&bytes, 1, 1).is_err());
        assert!(webp(&bytes, 1, 2).is_err());
        assert!(webp(&bytes[..bytes.len() - 1], 1, 1).is_err());
        let mut extended = bytes[..12].to_vec();
        extended.extend_from_slice(b"VP8X\x0a\0\0\0");
        extended.extend_from_slice(&[0; 10]);
        extended.extend_from_slice(&bytes[12..]);
        let size = (extended.len() as u32 - 8).to_le_bytes();
        extended[4..8].copy_from_slice(&size);
        assert!(webp(&extended, 1, 1).is_ok());
        extended[20] = 2; // animation
        assert!(webp(&extended, 1, 1).is_err());
        extended[20] = 0;
        extended[24] = 1; // 2 x 1 canvas, 1 x 1 inner frame
        assert!(webp(&extended, 2, 1).is_err());
        bytes.push(0);
        assert!(webp(&bytes, 1, 1).is_err());
    }
}
