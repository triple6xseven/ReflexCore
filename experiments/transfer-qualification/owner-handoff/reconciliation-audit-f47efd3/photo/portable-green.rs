use std::io::{BufRead, Seek, Cursor};
use tokio::sync::watch;
type Checked<T> = Result<T, &'static str>;
const PIXEL_LIMIT: u32=3840*2160;
const LEGACY_PIXELS:u32=8_000_000;
const INVALID:&str="INVALID";
const CANCEL:&str="CANCEL";
mod neural_runtime {
pub struct Headroom{pub available:usize,pub commit:usize}
pub fn local_resource_headroom()->Result<Headroom,()> { panic!("no actual resource sampling for low-size portable fixtures") }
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

fn active(stop: &watch::Receiver<()>) -> Checked<()> {
    if stop.has_changed().unwrap_or(true) {
        Err(CANCEL)
    } else {
        Ok(())
    }
}

// Decode one row at a time. Validate IHDR before allocating output buffers
// and consume through IEND, so a valid prefix cannot hide a truncated image.
fn check_png(
    mut source: impl BufRead + Seek,
    width: u32,
    height: u32,
    stop: &watch::Receiver<()>,
) -> Checked<()> {
    let mut options = png::DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_iccp_chunk(true);
    options.set_ignore_text_chunk(true);
    let mut decoder = png::Decoder::new_with_options(&mut source, options);
    decoder.set_limits(png::Limits {
        bytes: 16 * 1024 * 1024,
    });
    let head = decoder.read_header_info().map_err(|_| INVALID)?;
    if (head.width, head.height) != (width, height) {
        return Err("The downloaded image dimensions do not match the observed image.");
    }
    check_decode_budget(width, height)?;
    let mut image = decoder.read_info().map_err(|_| INVALID)?;
    if image.info().animation_control.is_some() || image.info().frame_control.is_some() {
        return Err(INVALID);
    }
    while image.next_row().map_err(|_| INVALID)?.is_some() {
        active(stop)?;
    }
    image.finish().map_err(|_| INVALID)?;
    if image.info().animation_control.is_some() || image.info().frame_control.is_some() { return Err(INVALID); }
    drop(image);
    if !source.fill_buf().map_err(|_| INVALID)?.is_empty() {
        return Err(INVALID);
    }
    Ok(())
}


    #[test]
    fn independent_png_decode_rejects_bad_dimensions_truncation_and_trailing_bytes() {
        let mut bytes = vec![];
        {
            let mut writer = png::Encoder::new(&mut bytes, 1, 1).write_header().unwrap();
            writer.write_image_data(&[127]).unwrap();
        }
        let (signal, stop) = watch::channel(());
        assert!(check_png(Cursor::new(&bytes), 1, 1, &stop).is_ok());
        assert!(check_png(Cursor::new(&bytes), 2, 1, &stop).is_err());
        assert!(check_png(Cursor::new(&bytes[..bytes.len() - 1]), 1, 1, &stop).is_err());
        bytes.push(0);
        assert!(check_png(Cursor::new(&bytes), 1, 1, &stop).is_err());
        bytes.pop();
        let mut damaged = bytes.clone();
        damaged[29] ^= 1;
        assert!(check_png(Cursor::new(&damaged), 1, 1, &stop).is_err());
        signal.send(()).unwrap();
        assert_eq!(check_png(Cursor::new(&bytes), 1, 1, &stop), Err(CANCEL));
    }

    #[test]
    fn png_readback_refuses_frame_control_discovered_only_after_idat() {
        let (_signal, stop) = watch::channel(());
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
                // Sequence 1 and a complete zlib stream for one gray pixel,
                // using filter 0. No valid acTL preceded IDAT.
                writer
                    .write_chunk(
                        png::chunk::fdAT,
                        &[0, 0, 0, 1, 0x78, 0x9c, 0x63, 0x90, 0x07, 0, 0, 0x21, 0, 0x20],
                    )
                    .unwrap();
            }
            writer.finish().unwrap();
            assert_eq!(
                check_png(Cursor::new(&bytes), 1, 1, &stop),
                if late_frame { Err(INVALID) } else { Ok(()) }
            );
        }
    }
fn main(){}
