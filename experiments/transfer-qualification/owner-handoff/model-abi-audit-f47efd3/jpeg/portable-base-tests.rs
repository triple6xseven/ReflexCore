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
