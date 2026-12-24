use std::io::Cursor;
type Checked<T> = Result<T, &'static str>;
const PIXEL_LIMIT: u32=3840*2160;
const LEGACY_PIXELS:u32=8_000_000;
const INVALID:&str="INVALID";
mod neural_runtime {
pub struct Headroom{pub available:usize,pub commit:usize}
pub fn local_resource_headroom()->Result<Headroom,()> { panic!("native resource sampling not used") }
}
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

fn jpeg(bytes: &[u8], width: u32, height: u32) -> Checked<()> {
    // Save/recovery verify the original encoded bytes, not a rotated copy.
    read_jpeg(bytes, Some((width, height))).map(|_| ())
}

// Read only the top-level TIFF IFD. Orientation is one inline SHORT; never
// follow pointers to other directories or arbitrary metadata payloads.
fn exif_orientation(tiff: &[u8]) -> Checked<u8> {
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return Err(INVALID),
    };
    let read16 = |data: &[u8]| -> Checked<u16> {
        let v = data.try_into().map_err(|_| INVALID)?;
        Ok(if little {
            u16::from_le_bytes(v)
        } else {
            u16::from_be_bytes(v)
        })
    };
    let read32 = |data: &[u8]| -> Checked<u32> {
        let v = data.try_into().map_err(|_| INVALID)?;
        Ok(if little {
            u32::from_le_bytes(v)
        } else {
            u32::from_be_bytes(v)
        })
    };
    if read16(tiff.get(2..4).ok_or(INVALID)?)? != 42 {
        return Err(INVALID);
    }
    let at = usize::try_from(read32(tiff.get(4..8).ok_or(INVALID)?)?).map_err(|_| INVALID)?;
    if at < 8 {
        return Err(INVALID);
    }
    let (count, entries) = tiff
        .get(at..)
        .ok_or(INVALID)?
        .split_at_checked(2)
        .ok_or(INVALID)?;
    let len = usize::from(read16(count)?) * 12;
    // The following IFD pointer is part of the table, but we need not use it.
    if entries.len() < len + 4 {
        return Err(INVALID);
    }
    let mut orientation = None;
    for entry in entries[..len].chunks_exact(12) {
        if read16(&entry[..2])? == 0x0112 {
            if orientation.is_some() || read16(&entry[2..4])? != 3 || read32(&entry[4..8])? != 1 {
                return Err(INVALID);
            }
            orientation = Some(
                u8::try_from(read16(&entry[8..10])?)
                    .ok()
                    .filter(|v| (1..=8).contains(v))
                    .ok_or(INVALID)?,
            );
        }
    }
    Ok(orientation.unwrap_or(1))
}

// zune exposes the most recent Exif APP1. Rule out conflicting copies before
// authorizing a transposed shape. Only inspect marker lengths before first SOS;
// the JPEG decoder still owns the actual compressed stream and validation.
fn unique_header_exif<'a>(bytes: &'a [u8], decoded: &[u8]) -> Checked<&'a [u8]> {
    let mut bytes = bytes.strip_prefix(&[0xff, 0xd8]).ok_or(INVALID)?;
    let mut exif = None;
    loop {
        bytes = bytes.strip_prefix(&[0xff]).ok_or(INVALID)?;
        let marker_at = bytes.iter().position(|&b| b != 0xff).ok_or(INVALID)?;
        let (&marker, payload) = bytes[marker_at..].split_first().ok_or(INVALID)?;
        match marker {
            0xda => break, // compressed scan follows its header
            0x01 => {
                // standalone TEM
                bytes = payload;
                continue;
            }
            0 | 0xd0..=0xd9 => return Err(INVALID),
            _ => {}
        }
        let length = usize::from(u16::from_be_bytes(
            payload
                .get(..2)
                .ok_or(INVALID)?
                .try_into()
                .map_err(|_| INVALID)?,
        ));
        let segment = payload.get(2..length).ok_or(INVALID)?;
        if marker == 0xe1 {
            if let Some(tiff) = segment.strip_prefix(b"Exif\0\0") {
                if exif.is_some() || tiff != decoded {
                    return Err(INVALID);
                }
                exif = Some(tiff);
            }
        }
        bytes = &payload[length..];
    }
    exif.ok_or(INVALID)
}

fn oriented_size(w: u32, h: u32, orientation: u8) -> (u32, u32) {
    if orientation >= 5 {
        (h, w)
    } else {
        (w, h)
    }
}

// Download verification binds the exact display dimensions approved in Chrome.
// JPEG stores coded dimensions; a unique valid Exif orientation can swap the
// axes. Bound header parsing, then compare the oriented dimensions before any
// full image allocation. Preserve the coded pixels until preview needs them.
fn read_jpeg(bytes: &[u8], expected: Option<(u32, u32)>) -> Checked<(u32, u32, u8, Vec<u8>)> {
    use zune_jpeg::{
        zune_core::{colorspace::ColorSpace, options::DecoderOptions},
        JpegDecoder,
    };

    if !bytes.starts_with(&[0xff, 0xd8])
        || !bytes.ends_with(&[0xff, 0xd9])
        || expected.is_some_and(|(w, h)| !valid_dimensions(w, h))
    {
        return Err(INVALID);
    }
    let max_side = expected.map(|(w, h)| w.max(h)).unwrap_or(8192);
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(max_side as usize)
        .set_max_height(max_side as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .jpeg_set_max_scans(32);
    let mut input = Cursor::new(bytes);
    let mut decoder = JpegDecoder::new_with_options(&mut input, options);
    decoder.decode_headers().map_err(|_| INVALID)?;
    let (w, h) = decoder.dimensions().ok_or(INVALID)?;
    let (w, h) = (
        u32::try_from(w).map_err(|_| INVALID)?,
        u32::try_from(h).map_err(|_| INVALID)?,
    );
    let exif = decoder
        .exif()
        .map(|data| unique_header_exif(bytes, data))
        .transpose()?;
    let orientation = exif.map(exif_orientation).transpose()?.unwrap_or(1);
    if expected.is_some_and(|dims| dims != oriented_size(w, h, orientation)) {
        return Err(INVALID);
    }
    check_decode_budget(w, h)?;
    let count = (w * h * 3) as usize;
    if decoder.output_buffer_size() != Some(count) {
        return Err(INVALID);
    }
    let mut pixels = image_buffer(w, h, Some(count))?;
    decoder.decode_into(&mut pixels).map_err(|_| INVALID)?;
    // Inter-scan metadata cannot change the approved orientation.
    if decoder.exif().map(Vec::as_slice) != exif || input.position() != bytes.len() as u64 {
        return Err(INVALID);
    }
    Ok((w, h, orientation, pixels))
}

pub(crate) fn decode_jpeg(
    bytes: &[u8],
    expected: Option<(u32, u32)>,
) -> Checked<(u32, u32, Vec<u8>)> {
    let (w, h, orientation, mut pixels) = read_jpeg(bytes, expected)?;
    if orientation == 1 {
        return Ok((w, h, pixels));
    }
    let (width, height) = oriented_size(w, h, orientation);
    let (stride, rows) = (w as usize, h as usize);
    let target = |i: usize| {
        let (x, y) = (i % stride, i / stride);
        let (x, y) = match orientation {
            2 => (stride - 1 - x, y),
            3 => (stride - 1 - x, rows - 1 - y),
            4 => (x, rows - 1 - y),
            5 => (y, x),
            6 => (rows - 1 - y, x),
            7 => (rows - 1 - y, stride - 1 - x),
            8 => (y, stride - 1 - x),
            _ => unreachable!("checked orientation"),
        };
        y * width as usize + x
    };
    if orientation < 5 {
        // Reflections and the 180-degree rotation are involutions.
        for i in 0..pixels.len() / 3 {
            let at = target(i);
            if i < at {
                for c in 0..3 {
                    pixels.swap(3 * i + c, 3 * at + c);
                }
            }
        }
        return Ok((width, height, pixels));
    }
    // A transposed preview needs one extra RGB plane, bounded by the same
    // pixel ceiling. The decoder has been dropped, and saves skip this step.
    let mut oriented = image_buffer(width, height, Some(pixels.len()))?;
    for (i, p) in pixels.chunks_exact(3).enumerate() {
        let at = target(i) * 3;
        oriented[at..at + 3].copy_from_slice(p);
    }
    Ok((width, height, oriented))
}


    // Generated 3x2 JPEG with six distinct RGB source pixels. APP1 metadata
    // is attached only in the tests below, leaving the scan bytes unchanged.
    fn generated_jpeg() -> Vec<u8> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        STANDARD
            .decode(concat!(
                "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAIBAQEBAQIBAQECAgICAgQDAgICAgUEBAMEBgUGBgYFBgYGBwkIBgcJBwYGCAsICQoKCgoKBggLDAsKDAkKCgr",
                "/2wBDAQICAgICAgUDAwUKBwYHCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgr/wAARCAACAAMDAREAAhEBAxEB",
                "/8QAFAABAAAAAAAAAAAAAAAAAAAACf/EAB0QAAIDAAIDAAAAAAAAAAAAAAECAwQFAAYHCAn/xAAVAQEBAAAAAAAAAAAAAAAAAAAFBv/EACARAAICAgICAwAAAAAAAAAAAAECAwQGIRESAAUUIiT",
                "/2gAMAwEAAhEDEQA/AC/+iWlo9c91fIOB16/NQo0tlYadKnKYoYIlgjCoiKQqqAAAAAABynw3K8o9Pg/pq1C9NDH8Km/VJXRe8laKSRuFYDtJI7SO3HLOzMxLEkgn9Fy3NL9nexYZidlmaeQsxJ2SSSSTskknfn//2Q=="
            ))
            .unwrap()
    }

    fn orientation_tiff(value: u8, little: bool) -> Vec<u8> {
        if little {
            vec![
                b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, value, 0, 0, 0, 0,
                0, 0, 0,
            ]
        } else {
            vec![
                b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, value, 0, 0, 0,
                0, 0, 0,
            ]
        }
    }

    fn with_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
        bytes.extend_from_slice(&u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        bytes.extend_from_slice(b"Exif\0\0");
        bytes.extend_from_slice(tiff);
        bytes.extend_from_slice(&jpeg[2..]);
        bytes
    }

    #[test]
    fn jpeg_orientation_binds_display_dimensions_and_preview_pixels() {
        let plain = generated_jpeg();
        let (w, h, raw) = decode_jpeg(&plain, None).unwrap();
        assert_eq!((w, h, raw.len()), (3, 2, 18));
        assert!(jpeg(&plain, 3, 2).is_ok());
        assert_eq!(jpeg(&plain, 2, 3), Err(INVALID));
        // Independent expected destination order, row by row. The same
        // encoded scan is decoded in every fixture, so no codec rounding
        // difference can hide an incorrectly mirrored/rotated preview.
        let order = [
            [0, 1, 2, 3, 4, 5],
            [2, 1, 0, 5, 4, 3],
            [5, 4, 3, 2, 1, 0],
            [3, 4, 5, 0, 1, 2],
            [0, 3, 1, 4, 2, 5],
            [3, 0, 4, 1, 5, 2],
            [5, 2, 4, 1, 3, 0],
            [2, 5, 1, 4, 0, 3],
        ];
        for (i, order) in order.iter().enumerate() {
            for little in [false, true] {
                let bytes = with_exif(&plain, &orientation_tiff(i as u8 + 1, little));
                let (w, h) = if i < 4 { (3, 2) } else { (2, 3) };
                assert!(jpeg(&bytes, w, h).is_ok(), "orientation {}", i + 1);
                assert_eq!(jpeg(&bytes, h, w), Err(INVALID));
                let expected: Vec<u8> = order
                    .iter()
                    .flat_map(|&i| raw[3 * i..3 * i + 3].iter().copied())
                    .collect();
                assert_eq!(decode_jpeg(&bytes, None), Ok((w, h, expected.clone())));
                assert_eq!(decode_jpeg(&bytes, Some((w, h))), Ok((w, h, expected)));
            }
        }
    }

    #[test]
    fn jpeg_does_not_authorize_an_ambiguous_or_malformed_orientation() {
        let plain = generated_jpeg();
        let valid = orientation_tiff(6, false);
        let mut wrong_type = valid.clone();
        wrong_type[13] = 4;
        let mut wrong_count = valid.clone();
        wrong_count[17] = 2;
        let mut offset = valid.clone();
        offset[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut duplicate_tag = valid[..22].to_vec();
        duplicate_tag[9] = 2;
        duplicate_tag.extend_from_slice(&valid[10..22]);
        duplicate_tag.extend_from_slice(&[0; 4]);
        for malformed in [
            orientation_tiff(0, false),
            orientation_tiff(9, true),
            wrong_type,
            wrong_count,
            offset,
            valid[..23].to_vec(),
            duplicate_tag,
        ] {
            let bytes = with_exif(&plain, &malformed);
            assert!(jpeg(&bytes, 3, 2).is_err());
            assert!(jpeg(&bytes, 2, 3).is_err());
            assert!(decode_jpeg(&bytes, None).is_err());
        }
        let bytes = with_exif(&with_exif(&plain, &valid), &orientation_tiff(1, true));
        assert!(jpeg(&bytes, 3, 2).is_err());
        assert!(jpeg(&bytes, 2, 3).is_err());
        assert!(decode_jpeg(&bytes, None).is_err());
        let bytes = with_exif(&plain, &valid);
        assert!(jpeg(&bytes, 2, 4).is_err());
        assert!(jpeg(&bytes, 8193, 1).is_err());
        assert!(jpeg(&bytes[..bytes.len() - 1], 2, 3).is_err());
    }
