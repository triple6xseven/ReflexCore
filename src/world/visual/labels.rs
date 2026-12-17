//! Windows OCR for one explicitly selected, session-bound RVF1 input.
//! No window discovery, capture, input, network client or persistent state.
use super::spatial::{Delta, Layout};
use super::{
    elapsed_us, packet_into, Clock, Entity, FrameState, Gate, Geometry, Packet, Result, Signal,
};
use serde::Serialize;
use std::io::{self, Read, Write};
use std::time::Instant;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

#[cfg(test)]
#[path = "counter_study.rs"]
mod counter_study;
#[path = "counters.rs"]
mod counters;
#[path = "field.rs"]
mod field;
pub(crate) use field::review_scan;

const MAX_LABELS: usize = 48;
const MAX_OUTPUT: usize = 32 * 1024;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Label {
    // Half-open, outward rounded in capture pixels, never screen coordinates.
    pub(super) left: u32,
    pub(super) top: u32,
    pub(super) right: u32,
    pub(super) bottom: u32,
    pub(super) text: String,
}

fn bounds(x: f32, w: f32, size: u32, factor: u32) -> Option<(u32, u32)> {
    let edge = x + w;
    if !x.is_finite()
        || !w.is_finite()
        || x < 0.0
        || w <= 0.0
        || edge <= x
        || edge > (size * factor) as f32
    {
        return None;
    }
    let a = (x / factor as f32).floor() as u32;
    let b = (edge / factor as f32).ceil() as u32;
    (a < b && b <= size).then_some((a, b))
}

// WinRT describes the word in deskewed bitmap coordinates. Rotate the four
// corners clockwise about the image center, then round the enclosing region
// outwards once. A box outside the capture cannot support a label.
struct Projection {
    size: Geometry,
    scale: u32,
    sin: f64,
    cos: f64,
}

impl Projection {
    fn new(size: Geometry, scale: u32, degrees: f64) -> Option<Self> {
        if !(1..=3).contains(&scale) || !(-360.0..=360.0).contains(&degrees) {
            return None;
        }
        let (sin, cos) = degrees.to_radians().sin_cos();
        Some(Self {
            size,
            scale,
            sin,
            cos,
        })
    }

    fn region(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(u32, u32, u32, u32)> {
        let (left, right) = bounds(x, width, self.size.width, self.scale)?;
        let (top, bottom) = bounds(y, height, self.size.height, self.scale)?;
        if self.sin == 0.0 && self.cos == 1.0 {
            return Some((left, top, right, bottom));
        }
        let cx = f64::from(self.size.width) / 2.0;
        let cy = f64::from(self.size.height) / 2.0;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (2.0 * cx, 2.0 * cy, 0.0_f64, 0.0_f64);
        for col in [f64::from(x), f64::from(x) + f64::from(width)] {
            for row in [f64::from(y), f64::from(y) + f64::from(height)] {
                let dx = col / f64::from(self.scale) - cx;
                let dy = row / f64::from(self.scale) - cy;
                let x = cx + dx * self.cos - dy * self.sin;
                let y = cy + dx * self.sin + dy * self.cos;
                if !(0.0..=2.0 * cx).contains(&x) || !(0.0..=2.0 * cy).contains(&y) {
                    return None;
                }
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        (min_x < max_x && min_y < max_y).then_some((
            min_x.floor() as u32,
            min_y.floor() as u32,
            max_x.ceil() as u32,
            max_y.ceil() as u32,
        ))
    }
}

fn safe_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= 96
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

const MAX_OCR_PIXELS: u64 = 4_000_000;

fn scale(size: Geometry, limit: u32, light: bool) -> Option<u32> {
    let desired = if light { 3 } else { 2 };
    (1..=desired).rev().find(|&s| {
        let w = size.width * s;
        let h = size.height * s;
        w <= limit && h <= limit && u64::from(w) * u64::from(h) <= MAX_OCR_PIXELS
    })
}

// A single Gray8 plane keeps the enlarged raster bounded. For light text,
// suppress saturated backgrounds and soften the boundary of each glyph.
// The filter reads a rolling three-row window, never a cloned bitmap.
fn prepare(src: &[u8], size: Geometry, factor: u32, light: bool) -> Vec<u8> {
    let row = size.width as usize * 4;
    let stride = size.width as usize * factor as usize;
    let capacity = stride * size.height as usize * factor as usize;
    let mut dst = Vec::with_capacity(capacity);
    for line in src.chunks_exact(row) {
        for p in line.chunks_exact(4) {
            let b = i32::from(p[0]);
            let g = i32::from(p[1]);
            let r = i32::from(p[2]);
            let v = if light {
                let intensity = (2 * b.min(g).min(r) + b.max(g).max(r)) / 3;
                255 - (8 * (intensity - 198) + 128).clamp(0, 255)
            } else {
                (29 * b + 150 * g + 77 * r + 128) >> 8
            };
            dst.extend_from_slice(&[v as u8; 3][..factor as usize]);
        }
        for _ in 1..factor {
            dst.extend_from_within(dst.len() - stride..);
        }
    }
    if light && stride > 2 && capacity > 2 * stride {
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

#[derive(Default, Serialize)]
struct Reading {
    language: String,
    labels: Vec<Label>,
    clipped: bool,
    rejected: u32,
    scale: u32,
    prepare_us: u64,
    recognize_us: u64,
    reconcile_us: u64,
    spatial: Option<Delta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<field::Field>,
}

fn recognize(
    engine: &OcrEngine,
    size: Geometry,
    image: &[u8],
    light: bool,
    counters_only: bool,
) -> Result<Reading> {
    let start = Instant::now();
    let mut reading = Reading::default();
    let limit = OcrEngine::MaxImageDimension()?;
    reading.language = engine
        .RecognizerLanguage()?
        .LanguageTag()?
        .to_string_lossy();
    let (page, size, factor, data) = if counters_only {
        reading.scale = 1;
        let Some((page, raster, data)) = counters::Page::prepare(size, image) else {
            reading.clipped = true;
            reading.prepare_us = elapsed_us(start.elapsed());
            return Ok(reading);
        };
        if data.is_empty() {
            reading.prepare_us = elapsed_us(start.elapsed());
            return Ok(reading);
        }
        if raster.width > limit || raster.height > limit {
            return Err("Unsupported counter raster".into());
        }
        (Some(page), raster, 1, data)
    } else {
        let factor = scale(size, limit, light).ok_or("Unsupported OCR dimensions")?;
        (None, size, factor, prepare(image, size, factor, light))
    };
    reading.scale = factor;
    let writer = DataWriter::new()?;
    writer.WriteBytes(&data)?;
    let pixels = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &pixels,
        BitmapPixelFormat::Gray8,
        (size.width * factor) as i32,
        (size.height * factor) as i32,
    )?;
    drop((data, pixels, writer));
    reading.prepare_us = elapsed_us(start.elapsed());
    let ocr = Instant::now();
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    bitmap.Close()?;
    reading.recognize_us = elapsed_us(ocr.elapsed());
    let angle = match result.TextAngle() {
        Ok(value) => value.Value()?,
        // The Windows projection maps a null optional IReference to Error::empty.
        Err(err) if err.code() == windows::core::Error::empty().code() => 0.0,
        Err(err) => return Err(err.into()),
    };
    let Some(projection) = Projection::new(size, factor, angle) else {
        reading.rejected = 1;
        return Ok(reading);
    };
    let lines = result.Lines()?;
    'lines: for n in 0..lines.Size()? {
        if n >= 128 {
            reading.clipped = true;
            break;
        }
        let words = lines.GetAt(n)?.Words()?;
        for i in 0..words.Size()? {
            if reading.labels.len() >= MAX_LABELS || reading.rejected >= 96 {
                reading.clipped = true;
                break 'lines;
            }
            let word = words.GetAt(i)?;
            let r = word.BoundingRect()?;
            let text = word.Text()?.to_string_lossy();
            if let Some((left, top, right, bottom)) = projection.region(r.X, r.Y, r.Width, r.Height)
            {
                if safe_text(&text) {
                    reading.labels.push(Label {
                        left,
                        top,
                        right,
                        bottom,
                        text,
                    });
                    continue;
                }
            }
            reading.rejected += 1;
        }
    }
    if let Some(page) = page {
        // A dropped word may be part of a larger number.
        reading.labels = if reading.clipped || reading.rejected != 0 {
            vec![]
        } else {
            page.project(reading.labels)
        };
    }
    Ok(reading)
}

impl Reading {
    // Account for small same-frame reads in the worker's existing totals.
    // Do not carry clipped words or any crop into the next observation.
    fn focused(
        &mut self,
        engine: &OcrEngine,
        size: Geometry,
        mut crop: Vec<u8>,
        started: Instant,
    ) -> Option<Vec<Label>> {
        let result = recognize(engine, size, &crop, true, false);
        crop.fill(0);
        let elapsed = elapsed_us(started.elapsed());
        let ocr = result.as_ref().map_or(elapsed, |r| r.recognize_us);
        self.prepare_us += elapsed.saturating_sub(ocr);
        self.recognize_us += ocr;
        let focused = result.ok()?;
        (!focused.clipped && focused.rejected == 0).then_some(focused.labels)
    }
}

struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn read_binding(reader: &mut impl Read) -> io::Result<Option<(Entity, bool, bool)>> {
    let mut header = [0u8; 37];
    if reader.read(&mut header[..1])? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[1..])?;
    let compare = &header[..4] == b"ROW2";
    if (!compare && &header[..4] != b"ROW1")
        || !header[4..36].iter().all(|c| c.is_ascii_hexdigit())
        || header[36] > 1
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some((
        Entity {
            id: String::from_utf8_lossy(&header[4..36]).into_owned(),
            generation: "selected-window".to_owned(),
        },
        header[36] == 1,
        compare,
    )))
}

fn validate(gate: &mut Gate, source: &Entity, packet: Packet, now: i64) -> Result<bool> {
    // Ownership here is of this pipe. Studio independently checks PID, process
    // birth, HWND and generation. No fixture or input capability is issued.
    if packet.status != Signal::Live {
        return Err("Expected live packet".into());
    }
    match gate.observe(source, source == &gate.source, packet, now) {
        FrameState::Known(_) => Ok(true),
        FrameState::Stale => Ok(false),
        _ => Err("Frame binding changed".into()),
    }
}

pub(in super::super) fn run(counters_only: bool) -> Result<()> {
    let clock = Clock::start()?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut pixels = Vec::new();
    let mut gate: Option<Gate> = None;
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _runtime = Runtime;
    let mut engine = None;
    let mut study: Option<field::Study> = None;
    while let Some((source, light, compare)) = read_binding(&mut input)? {
        if counters_only && compare {
            return Err("Field estimates require the label stream".into());
        }
        if !compare {
            study = None;
        }
        if counters_only && !light {
            return Err("Small counters require bright labels".into());
        }
        let packet = packet_into(
            &mut input,
            false,
            || clock.now().map_err(|_| io::ErrorKind::Other.into()),
            Some(&mut pixels),
        )?;
        let current = gate.get_or_insert_with(|| Gate::new(source.clone()));
        let mut reading = Reading::default();
        let mut status = "expired";
        let last = current.layout.take();
        let mut support = None;
        if validate(current, &source, packet, clock.now()?)? {
            if engine.is_none() {
                engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()
            }
            match engine
                .as_ref()
                .and_then(|e| recognize(e, packet.size, &pixels, light, counters_only).ok())
            {
                None => status = "unavailable",
                Some(mut value) => {
                    if compare
                        && light
                        && !value.clipped
                        && value.rejected == 0
                        && value.labels.len() < MAX_LABELS
                        && clock.now()?.saturating_sub(packet.captured) < 3_500_000
                    {
                        if let Some(engine) = engine.as_ref() {
                            field::read_missing_value(engine, packet.size, &pixels, &mut value);
                            if let Some(active) = study.as_ref() {
                                if clock.now()?.saturating_sub(packet.captured) < 3_500_000 {
                                    active.read_counter(engine, packet, &pixels, &mut value);
                                }
                            }
                        }
                    }
                    if let Some(frame) = current.current_at_readback(&source, packet, clock.now()?)
                    {
                        let start = Instant::now();
                        let (delta, tiles) = Layout::compare(
                            last.as_ref(),
                            frame,
                            &pixels,
                            &value.labels,
                            light,
                            value.clipped || value.rejected != 0,
                        );
                        value.reconcile_us = elapsed_us(start.elapsed());
                        if compare {
                            value.field =
                                Some(study.get_or_insert_with(field::Study::default).observe(
                                    packet,
                                    &pixels,
                                    &value.labels,
                                    &delta,
                                    clock.now()?,
                                ));
                        }
                        if current
                            .current_at_readback(&source, packet, clock.now()?)
                            .is_some()
                        {
                            status = "observed";
                            value.spatial = Some(delta);
                            support = Some((frame, tiles));
                            reading = value;
                        }
                    }
                }
            }
        }
        if status != "observed" {
            if let Some(active) = study.as_mut() {
                active.gap();
            }
        }
        pixels.fill(0);
        let receipt = serde_json::to_vec(&serde_json::json!({
            "schema": if compare { "reflexcore.world.routes.v1" } else if counters_only { "reflexcore.world.counters.v1" } else { "reflexcore.world.labels.v1" },
            "source":source.id, "status":status,
            "generation":packet.generation,"sequence":packet.sequence, "captured":packet.captured,
            "width":packet.size.width, "height":packet.size.height, "light": light,
            "reading":reading,
        }))?;
        if receipt.len() > MAX_OUTPUT {
            return Err("Labels too large".into());
        }
        // A single prior observation, moved rather than cloned. Its words are
        // used only for correspondence and can never supply missing labels.
        if let (Some((frame, tiles)), Some(delta)) = (support, reading.spatial) {
            current.layout = Some(Layout::retain(frame, delta, reading.labels, light, tiles));
        }
        output.write_all(&(receipt.len() as u32).to_le_bytes())?;
        output.write_all(&receipt)?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::MAX_AGE_100NS;
    use super::*;
    use std::io::Cursor;

    fn source(id: &str) -> Entity {
        Entity {
            id: id.to_owned(),
            generation: "selected-window".to_owned(),
        }
    }

    fn raster() -> Vec<u8> {
        let mut bytes = Vec::from(*b"RVF1");
        for x in [0u32, 2, 1] {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        for x in [1u64, 5, 11] {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        bytes.extend_from_slice(&[200, 179, 255, 255, 200, 180, 255, 255]);
        bytes
    }

    #[test]
    fn scaling_is_bounded_and_inverts_light_labels_without_forging_edges() {
        let size = Geometry {
            width: 2,
            height: 1,
        };
        let pixels = [10, 20, 30, 255, 255, 255, 255, 255];
        let scaled = prepare(&pixels, size, 2, true);
        assert_eq!(scaled, [255, 255, 0, 0, 255, 255, 0, 0]);
        assert_eq!(prepare(&pixels, size, 1, false), [22, 255]);
        let mut center = vec![0u8; 4 * 3 * 3];
        center[16..20].fill(255);
        let adjusted = prepare(
            &center,
            Geometry {
                width: 3,
                height: 3,
            },
            3,
            true,
        );
        assert_eq!(adjusted.len(), 81);
        assert_eq!(adjusted[40], 0);
        assert_eq!(adjusted[30], 127);
        assert_eq!(adjusted[29], 255);
        assert_eq!(
            scale(
                Geometry {
                    width: 960,
                    height: 540
                },
                4096,
                true
            ),
            Some(2)
        );
        assert_eq!(
            scale(
                Geometry {
                    width: 882,
                    height: 496
                },
                4096,
                true
            ),
            Some(3)
        );
        assert_eq!(
            scale(
                Geometry {
                    width: 882,
                    height: 496
                },
                4096,
                false
            ),
            Some(2)
        );
        assert_eq!(
            scale(
                Geometry {
                    width: 960,
                    height: 1280
                },
                4096,
                true
            ),
            Some(1)
        );
        assert_eq!(scale(size, 1, true), None);
        assert_eq!(bounds(1.0, 2.1, 2, 2), Some((0, 2)));
        for (x, w) in [
            (0.0, 0.0),
            (-0.2, 0.3),
            (3.1, 1.0),
            (f32::NAN, 1.0),
            (1.0, f32::INFINITY),
        ] {
            assert_eq!(bounds(x, w, 2, 2), None)
        }
        assert!(safe_text("Labels"));
        assert!(!safe_text("A\u{202e}B"));
        assert!(!safe_text("\n"));
        assert!(!safe_text(&"x".repeat(97)));
    }

    #[test]
    fn calibrated_word_boxes_are_projected_in_capture_space() {
        // Independent en-US Windows OCR on the owned Studio fixture.
        // The first label was rejected by the former one-degree cutoff.
        let size = Geometry {
            width: 336,
            height: 240,
        };
        let p = Projection::new(size, 3, 4.5).unwrap();
        assert_eq!(p.region(136., 171., 245., 73.), Some((48, 47, 133, 79)));
        assert_eq!(p.region(411., 159., 123., 63.), Some((140, 50, 184, 75)));
        let p = Projection::new(size, 3, -4.5).unwrap();
        assert_eq!(p.region(627., 171., 245., 73.), Some((203, 47, 288, 79)));
        assert_eq!(p.region(0., 0., 15., 12.), None);
        assert!(p.region(100., 100., f32::NAN, 50.).is_none());
        assert!(Projection::new(size, 3, f64::INFINITY).is_none());
        assert!(Projection::new(size, 3, f64::NAN).is_none());
        assert!(Projection::new(size, 0, 0.).is_none());
    }

    #[test]
    fn rolling_filter_matches_a_dense_reference_on_edges_and_odd_sizes() {
        for (width, height) in [(1, 1), (2, 5), (11, 3), (37, 19)] {
            let size = Geometry { width, height };
            let mut raw = vec![0; (width * height * 4) as usize];
            for (i, p) in raw.chunks_exact_mut(4).enumerate() {
                p.copy_from_slice(&[
                    128 + (i * 13 % 128) as u8,
                    155 + (i * 37 % 100) as u8,
                    170 + (i * 11 % 86) as u8,
                    i as u8,
                ]);
            }
            for factor in 1..=3 {
                let stride = width * factor;
                let rows = height * factor;
                let mut mono = Vec::new();
                for y in 0..rows {
                    for x in 0..stride {
                        let at = (4 * (y / factor * width + x / factor)) as usize;
                        let rgb = &raw[at..at + 3];
                        let brightness = (2 * i32::from(*rgb.iter().min().unwrap())
                            + i32::from(*rgb.iter().max().unwrap()))
                            / 3;
                        mono.push(255 - (8 * (brightness - 198) + 128).clamp(0, 255));
                    }
                }
                let mut expected = mono.clone();
                let s = stride as usize;
                for y in 1..rows - 1 {
                    for x in 1..stride - 1 {
                        let i = (y * stride + x) as usize;
                        let peak = [mono[i - 1], mono[i + 1], mono[i - s], mono[i + s]]
                            .into_iter()
                            .max()
                            .unwrap();
                        expected[i] = (peak + mono[i]) / 2;
                    }
                }
                assert_eq!(
                    prepare(&raw, size, factor, true),
                    expected
                        .into_iter()
                        .map(|value| value as u8)
                        .collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn native_label_input_and_readback_are_bound_to_the_frame() {
        let mut pixels = vec![];
        let data = raster();
        let packet =
            packet_into(&mut Cursor::new(&data), false, || Ok(12), Some(&mut pixels)).unwrap();
        assert_eq!(pixels, &data[40..]);
        assert!(packet_into(
            &mut Cursor::new(&data[..47]),
            false,
            || Ok(12),
            Some(&mut pixels)
        )
        .is_err());
        let first = source("first");
        let mut gate = Gate::new(first.clone());
        assert!(validate(&mut gate, &first, packet, 12).unwrap());
        assert!(gate
            .current_at_readback(&first, packet, packet.captured + MAX_AGE_100NS + 1)
            .is_none());
        assert!(validate(&mut gate, &first, packet, 13).is_err());
        let second = Packet {
            captured: 15,
            received: 16,
            sequence: 6,
            ..packet
        };
        assert!(!validate(&mut gate, &first, second, 16 + MAX_AGE_100NS).unwrap());
        assert!(validate(&mut gate, &source("replacement"), second, 16).is_err());
        assert!(gate.retired);
    }

    #[test]
    #[ignore = "requires local Windows OCR language resources"]
    fn windows_gray8_reader_accepts_generated_pixels() -> Result<()> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let _runtime = Runtime;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let size = Geometry {
            width: 351,
            height: 93,
        };
        let pixels = vec![255u8; size.width as usize * size.height as usize * 4];
        for light in [false, true] {
            let r = recognize(&engine, size, &pixels, light, false)?;
            assert!(!r.language.is_empty());
            assert!(r.labels.is_empty());
            assert_eq!(r.scale, if light { 3 } else { 2 });
        }
        Ok(())
    }

    #[test]
    fn pipe_envelope_is_complete_and_excludes_arbitrary_options() {
        let mut bytes = b"ROW10123456789abcdef0123456789abcdef\x01".to_vec();
        let parsed = read_binding(&mut Cursor::new(&bytes)).unwrap().unwrap();
        assert_eq!(parsed.0.id, "0123456789abcdef0123456789abcdef");
        assert!(parsed.1 && !parsed.2);
        bytes[3] = b'2';
        assert!(read_binding(&mut Cursor::new(&bytes)).unwrap().unwrap().2);
        bytes[3] = b'3';
        assert!(read_binding(&mut Cursor::new(&bytes)).is_err());
        bytes[3] = b'1';
        assert!(read_binding(&mut Cursor::new(&bytes[..36])).is_err());
        bytes[36] = 3;
        assert!(read_binding(&mut Cursor::new(&bytes)).is_err());
        bytes[36] = 0;
        bytes[5] = b'!';
        assert!(read_binding(&mut Cursor::new(&bytes)).is_err());
        assert!(read_binding(&mut Cursor::new(Vec::<u8>::new()))
            .unwrap()
            .is_none());
    }
}
