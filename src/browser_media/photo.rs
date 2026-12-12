//! Match the approved source and destination, then verify the exact downloaded
//! bytes. No transcoding or codec selection by server-supplied filename.
use super::*;
use std::io::Cursor;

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
        if !(1..=8192).contains(&self.width)
            || !(1..=8192).contains(&self.height)
            || u64::from(self.width) * u64::from(self.height) > PIXEL_LIMIT
        {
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
    if w == 0
        || h == 0
        || (w as u64) * (h as u64) > PIXEL_LIMIT
        || expected.is_some_and(|(x, y)| (w, h) != (x as usize, y as usize))
    {
        return Err(INVALID);
    }
    let pixels = decoder.decode().map_err(|_| INVALID)?;
    if input.position() != bytes.len() as u64 {
        return Err(INVALID);
    }
    Ok((w as u32, h as u32, pixels))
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
            b"VP8X" if data.len() == 10 && data[0] & 2 == 0 && !frame => continue,
            b"ICCP" | b"ALPH" | b"EXIF" | b"XMP " => continue,
            _ => return Err(INVALID),
        };
        if frame || dims != (width, height) {
            return Err(INVALID);
        }
        frame = true;
    }
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    if !frame || decoder.is_animated() || decoder.dimensions() != (width, height) {
        return Err(INVALID);
    }
    let len = decoder.output_buffer_size().ok_or(INVALID)?;
    let mut pixels = vec![0u8; len];
    decoder.read_image(&mut pixels).map_err(|_| INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;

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
