//! One explicitly selected WebP per child. A preview binds the source and
//! destination. Only an exact conversion request may publish a new file.
mod naming;
mod output;
pub(crate) mod shelf;
use crate::{
    browser_media as media, file_intelligence as files, local_files as local, task_integrity,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek, Write};
use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};

type Checked<T> = Result<T, &'static str>;
const MAX_SOURCE: u64 = 8 * 1024 * 1024;
const INVALID: &str =
    "Choose one complete static WebP up to 8 MiB, 8,294,400 pixels (4K UHD) and 8,192 per side.";
const META: &str = "Animated WebP and files with ICC, EXIF or XMP metadata are unsupported.";
const REFUSED: &str = "Choose an ordinary local WebP and an existing local output folder. Links and placeholders are unsupported.";
const STALE: &str = "The preview no longer matches. Preview the file and destination again.";
const EXISTS: &str = "The PNG already exists or cannot be created. Choose another folder.";
const WRITE: &str = "Could not stage the PNG. Check destination access and free space.";
const MISMATCH: &str = "PNG readback did not match the decoded source.";
const CANCEL: &str = "Cancelled before publication.";

#[derive(Deserialize)]
#[serde(untagged)]
enum Source {
    Local(PathBuf),
    Shelf(shelf::inventory::Selection),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    action: String,
    source: Source,
    folder: PathBuf,
    compression: String,
    expected: Option<String>,
    #[serde(default, deserialize_with = "naming::requested")]
    naming: Option<naming::Template>,
    #[serde(default, deserialize_with = "requested_run")]
    run: Option<String>,
}

// Omission keeps the original protocol. Explicit null is not consent.
fn requested_run<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    String::deserialize(input).map(Some)
}

#[derive(Default, Serialize)]
struct Reply {
    status: &'static str,
    reason: &'static str,
    expected: String,
    output: PathBuf,
    width: u32,
    height: u32,
    alpha: bool,
    source_bytes: u64,
    output_bytes: u64,
    sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<String>,
}

fn active(stop: &AtomicBool) -> Checked<()> {
    if stop.load(Ordering::Acquire) {
        Err(CANCEL)
    } else {
        Ok(())
    }
}

fn chunk<'a>(input: &mut &'a [u8]) -> Checked<(&'a [u8], &'a [u8])> {
    let (header, data) = input.split_at_checked(8).ok_or(INVALID)?;
    let len = u32::from_le_bytes(header[4..].try_into().map_err(|_| INVALID)?) as usize;
    let (payload, rest) = data.split_at_checked(len).ok_or(INVALID)?;
    *input = if len % 2 == 0 {
        rest
    } else {
        rest.strip_prefix(&[0]).ok_or(INVALID)?
    };
    Ok((&header[..4], payload))
}

#[derive(Clone, Copy, PartialEq)]
enum WebpUse {
    Convert,
    Preview,
}

// A transient thumbnail can sample the coded channels of a profiled image.
// Batch would tag its output as sRGB, so it must refuse a source profile.
fn inspect(data: &[u8], purpose: WebpUse) -> Checked<(u32, u32, Option<usize>)> {
    if data.len() < 20
        || &data[..4] != b"RIFF"
        || &data[8..12] != b"WEBP"
        || u32::from_le_bytes(data[4..8].try_into().map_err(|_| INVALID)?) as usize
            != data.len() - 8
    {
        return Err(INVALID);
    }
    let mut input = &data[12..];
    let (mut tag, mut frame) = chunk(&mut input)?;
    let mut canvas = None;
    let mut alpha = false;
    if tag == b"VP8X" {
        if frame.len() != 10 || frame[1..4] != [0; 3] {
            return Err(INVALID);
        }
        let profile = frame[0] & 0x20 != 0;
        if frame[0] & !0x30 != 0 || (profile && purpose == WebpUse::Convert) {
            return Err(META);
        }
        let length = |i: usize| 1 + u32::from_le_bytes([frame[i], frame[i + 1], frame[i + 2], 0]);
        canvas = Some((length(4), length(7)));
        alpha = frame[0] & 0x10 != 0;
        if profile {
            // Admit exactly one declared profile before ALPH or the still
            // frame. Keep the opaque bytes out of IPC and color transforms.
            let (kind, bytes) = chunk(&mut input)?;
            if kind != b"ICCP" || bytes.is_empty() {
                return Err(INVALID);
            }
        }
        (tag, frame) = chunk(&mut input)?;
    }
    let extra_alpha = tag == b"ALPH";
    if extra_alpha {
        let (w, h) = canvas.ok_or(INVALID)?;
        if !alpha
            || frame.len() < 2
            || frame[0] & 0xe2 != 0
            || (frame[0] & 1 == 0 && (frame.len() - 1) as u64 != u64::from(w) * u64::from(h))
        {
            return Err(INVALID);
        }
        (tag, frame) = chunk(&mut input)?;
    }
    let (width, height, hint) = match tag {
        b"VP8 " if frame.len() >= 10 && frame[3..6] == [0x9d, 1, 0x2a] && alpha == extra_alpha => (
            u16::from_le_bytes([frame[6], frame[7]]) as u32,
            u16::from_le_bytes([frame[8], frame[9]]) as u32,
            None,
        ),
        b"VP8L" if !extra_alpha && frame.len() >= 5 && frame[0] == 0x2f && frame[4] & 0xe0 == 0 => {
            let header = u32::from_le_bytes(frame[1..5].try_into().map_err(|_| INVALID)?);
            let hint = if canvas.is_some() {
                (!alpha).then_some(20)
            } else {
                (frame[4] & 0x10 == 0).then_some(24)
            };
            (1 + (header & 0x3fff), 1 + ((header >> 14) & 0x3fff), hint)
        }
        b"ANIM" | b"ANMF" | b"EXIF" | b"ICCP" | b"XMP " => return Err(META),
        _ => return Err(INVALID),
    };
    if !input.is_empty()
        || canvas.is_some_and(|dims| dims != (width, height))
        || !media::valid_dimensions(width, height)
    {
        return Err(INVALID);
    }
    Ok((width, height, hint))
}

struct Image {
    width: u32,
    height: u32,
    alpha: bool,
    pixels: Vec<u8>,
}

impl Image {
    fn decode(mut data: Vec<u8>, purpose: WebpUse) -> Checked<Self> {
        let (width, height, hint) = inspect(&data, purpose)?;
        media::check_decode_budget(width, height)?;
        // VP8L alpha_used is advisory. Ask image-webp for all channels by
        // setting the hint only in the private decoder buffer, after hashing.
        // Discard a synthetic alpha channel only if every pixel is opaque.
        if let Some(at) = hint {
            data[at] |= 0x10;
        }
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(data)).map_err(|_| INVALID)?;
        decoder.set_memory_limit(64 * 1024 * 1024);
        if decoder.is_animated() || decoder.dimensions() != (width, height) {
            return Err(INVALID);
        }
        let mut alpha = decoder.has_alpha();
        let mut pixels = media::image_buffer(width, height, decoder.output_buffer_size())?;
        decoder.read_image(&mut pixels).map_err(|_| INVALID)?;
        if hint.is_some() && alpha && pixels.chunks_exact(4).all(|p| p[3] == 255) {
            let count = pixels.len() / 4;
            for i in 0..count {
                pixels.copy_within(4 * i..4 * i + 3, 3 * i);
            }
            pixels.truncate(count * 3);
            alpha = false;
        }
        Ok(Self {
            width,
            height,
            alpha,
            pixels,
        })
    }

    fn color(&self) -> png::ColorType {
        if self.alpha {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        }
    }

    fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.pixels
            .chunks_exact(self.pixels.len() / self.height as usize)
    }

    fn encode(&self, out: impl Write, level: png::Compression, stop: &AtomicBool) -> Checked<()> {
        let mut encoder = png::Encoder::new(out, self.width, self.height);
        encoder.set_color(self.color());
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder.set_compression(level);
        let mut writer = encoder.write_header().map_err(|_| WRITE)?;
        let mut stream = writer
            .stream_writer_with_size(64 * 1024)
            .map_err(|_| WRITE)?;
        for row in self.rows() {
            active(stop)?;
            stream.write_all(row).map_err(|_| WRITE)?;
        }
        stream.finish().map_err(|_| WRITE)?;
        writer.finish().map_err(|_| WRITE)
    }

    fn verify(&self, mut source: impl BufRead + Seek, stop: &AtomicBool) -> Checked<()> {
        let mut options = png::DecodeOptions::default();
        options.set_ignore_checksums(false);
        options.set_skip_ancillary_crc_failures(false);
        let mut decoder = png::Decoder::new_with_options(&mut source, options);
        decoder.set_limits(png::Limits {
            bytes: 16 * 1024 * 1024,
        });
        let mut reader = decoder.read_info().map_err(|_| MISMATCH)?;
        let info = reader.info();
        if (info.width, info.height) != (self.width, self.height)
            || info.color_type != self.color()
            || info.bit_depth != png::BitDepth::Eight
            || info.interlaced
            || info.srgb != Some(png::SrgbRenderingIntent::Perceptual)
            || info.animation_control.is_some()
            || info.frame_control.is_some()
        {
            return Err(MISMATCH);
        }
        for pixels in self.rows() {
            active(stop)?;
            let row = reader.next_row().map_err(|_| MISMATCH)?.ok_or(MISMATCH)?;
            if row.data() != pixels {
                return Err(MISMATCH);
            }
        }
        reader.finish().map_err(|_| MISMATCH)?;
        drop(reader);
        if !source.fill_buf().map_err(|_| MISMATCH)?.is_empty() {
            return Err(MISMATCH);
        }
        Ok(())
    }
}

fn ordinary(file: &File) -> Checked<local::FileIdentity> {
    if !local::ordinary_single_link(file).map_err(|_| REFUSED)? {
        return Err(REFUSED);
    }
    local::file_identity(file).map_err(|_| REFUSED)
}

fn available(folder: &Path) -> Checked<u64> {
    let path: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut bytes = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut bytes), None, None) }
        .map_err(|_| WRITE)?;
    Ok(bytes)
}

fn readback(
    path: &Path,
    id: local::FileIdentity,
    length: u64,
    stop: &AtomicBool,
) -> Checked<(File, String)> {
    // The owning handle retains exclusive write and rename authority.
    active(stop)?;
    let reader = local::open(path, true, 7).map_err(|_| MISMATCH)?;
    check_reader(reader, id, length, Some(stop))
}

fn check_reader(
    mut reader: File,
    id: local::FileIdentity,
    length: u64,
    stop: Option<&AtomicBool>,
) -> Checked<(File, String)> {
    if ordinary(&reader)? != id || reader.metadata().map_err(|_| MISMATCH)?.len() != length {
        return Err(MISMATCH);
    }
    let hash = digest_with_stop(&mut reader, length, stop)?;
    reader.rewind().map_err(|_| MISMATCH)?;
    if let Some(stop) = stop {
        active(stop)?;
    }
    Ok((reader, hash))
}

// Shelf and post-publication verification must complete even after Stop.
fn digest_reader(reader: &mut File, length: u64) -> Checked<String> {
    digest_with_stop(reader, length, None)
}

fn digest_with_stop(
    reader: &mut impl Read,
    length: u64,
    stop: Option<&AtomicBool>,
) -> Checked<String> {
    let check = || stop.map_or(Ok(()), active);
    let mut buffer = [0; 32768];
    let mut hash = Sha256::new();
    let mut left = length;
    while left > 0 {
        check()?;
        let limit = left.min(buffer.len() as u64) as usize;
        let n = match reader.read(&mut buffer[..limit]) {
            Ok(0) => return Err(MISMATCH),
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(MISMATCH),
        };
        check()?;
        hash.update(&buffer[..n]);
        left -= n as u64;
    }
    check()?;
    if reader.read(&mut [0]).map_err(|_| MISMATCH)? != 0 {
        return Err(MISMATCH);
    }
    check()?;
    Ok(format!("{:x}", hash.finalize()))
}

fn read_source(reader: impl Read, length: u64, stop: &AtomicBool) -> Checked<(Vec<u8>, String)> {
    active(stop)?;
    let mut reader = reader.take(length + 1);
    let mut bytes = Vec::with_capacity(length as usize);
    let mut hash = Sha256::new();
    let mut buffer = [0; 32768];
    loop {
        active(stop)?;
        let n = match reader.read(&mut buffer) {
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(REFUSED),
        };
        if n == 0 {
            break;
        }
        if n as u64 > length - bytes.len() as u64 {
            return Err(STALE);
        }
        active(stop)?;
        hash.update(&buffer[..n]);
        bytes.extend_from_slice(&buffer[..n]);
    }
    if bytes.len() as u64 != length {
        return Err(STALE);
    }
    active(stop)?;
    Ok((bytes, format!("{:x}", hash.finalize())))
}

fn process(req: Request, stop: &AtomicBool) -> Checked<Reply> {
    active(stop)?;
    let level = match req.compression.as_str() {
        "fast" => png::Compression::Fast,
        "balanced" => png::Compression::Balanced,
        "small" => png::Compression::High,
        _ => return Err("Choose Fast, Balanced or Small PNG compression."),
    };
    let convert = match (req.action.as_str(), req.expected.as_ref()) {
        ("preview", None) => false,
        ("convert", Some(token)) if token.len() == 64 => true,
        _ => return Err(STALE),
    };
    if req
        .run
        .as_deref()
        .is_some_and(|run| !convert || !shelf::valid_run(run))
    {
        return Err("A Shelf run is only valid on an approved conversion.");
    }
    let (requested, selection) = match req.source {
        Source::Local(path) => (path, None),
        Source::Shelf(key) => {
            let (path, selected) = key.resolve()?;
            (path, Some(selected))
        }
    };
    let name = requested
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(REFUSED)?;
    if !local::index_name(name)
        || !requested
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("webp"))
    {
        return Err(INVALID);
    }
    let parent = files::batch_folder(requested.parent().ok_or(REFUSED)?).map_err(|_| REFUSED)?;
    let folder = files::batch_folder(&req.folder).map_err(|_| REFUSED)?;
    let source = parent.path.join(name);
    // Keep the original fast collision check and wire contract for the
    // default path. A template can depend on the verified input dimensions.
    let standard = if req.naming.is_none() {
        Some(available_name(
            folder.path.join(name).with_extension("png"),
        )?)
    } else {
        None
    };
    // Read attributes before content to reject placeholders, aliases and
    // oversize inputs. Keep the source and both ancestor chains pinned.
    let pin = local::open(&source, false, 1).map_err(|_| REFUSED)?;
    let identity = ordinary(&pin)?;
    let directory_id = |dir: &local::Directory| {
        dir.index_handle()
            .and_then(local::object_identity)
            .map(|id| id.parts())
            .map_err(|_| REFUSED)
    };
    let parent_id = directory_id(&parent)?;
    if let Some(selected) = &selection {
        selected.check(parent_id, &pin)?;
    }
    let metadata = pin.metadata().map_err(|_| REFUSED)?;
    let length = metadata.len();
    if !(1..=MAX_SOURCE).contains(&length) {
        return Err(INVALID);
    }
    let reader = local::open_for_readback(&source).map_err(|_| REFUSED)?;
    if ordinary(&reader)? != identity {
        return Err(STALE);
    }
    let (bytes, digest) = read_source(reader, length, stop)?;
    let output = match &req.naming {
        Some(naming) => {
            let (width, height, _) = inspect(&bytes, WebpUse::Convert)?;
            let stem = requested
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or(INVALID)?;
            let filename = naming.render(stem, width, height)?;
            available_name(folder.path.join(filename))?
        }
        None => standard.ok_or(REFUSED)?,
    };
    let mut proof = serde_json::to_vec(&(
        "reflexcore.webp-png.v1",
        &requested,
        &req.folder,
        &output,
        &req.compression,
        parent_id,
        directory_id(&folder)?,
        identity.parts(),
        length,
        &digest,
        metadata.creation_time(),
        metadata.last_write_time(),
        metadata.file_attributes(),
    ))
    .map_err(|_| REFUSED)?;
    if let Some(selected) = &selection {
        selected.bind(&digest, &mut proof)?;
    }
    if let Some(naming) = &req.naming {
        // Distinct recipes can render the same name. Approval covers both.
        serde_json::to_writer(&mut proof, &("reflexcore.png-naming.v1", naming))
            .map_err(|_| REFUSED)?;
    }
    let expected = format!("{:x}", Sha256::digest(&proof));
    if convert && req.expected.as_ref() != Some(&expected) {
        return Err(STALE);
    }
    active(stop)?;
    let image = Image::decode(bytes, WebpUse::Convert)?;
    active(stop)?;
    let budget = 2 * image.pixels.len() as u64 + 256 * 1024;
    if available(&folder.path)? < budget {
        return Err("Insufficient free space to stage this PNG.");
    }
    let mut reply = Reply {
        status: "ready",
        reason: "Preview checked. The original will stay in place.",
        expected,
        output,
        width: image.width,
        height: image.height,
        alpha: image.alpha,
        source_bytes: length,
        ..Default::default()
    };
    if !convert {
        if let Some(selected) = &selection {
            selected.while_current(|| active(stop))?;
        }
        active(stop)?;
        return Ok(reply);
    }
    let scratch = format!(".reflex-batch-{}.partial", task_integrity::run_id());
    let stage = output::OutputStage::create(&folder, &scratch).map_err(|_| WRITE)?;
    let writer = stage.writer();
    let stage_id = ordinary(writer)?;
    image.encode(writer, level, stop)?;
    writer.sync_all().map_err(|_| WRITE)?;
    reply.output_bytes = writer.metadata().map_err(|_| WRITE)?.len();
    if !(1..=budget).contains(&reply.output_bytes) {
        return Err(WRITE);
    }
    let (reader, hash) = readback(stage.path(), stage_id, reply.output_bytes, stop)?;
    image.verify(BufReader::new(reader), stop)?;
    reply.sha256 = hash;
    if readback(&source, identity, length, stop)?.1 != digest {
        return Err(STALE);
    }
    let publish = || {
        active(stop)?;
        stage.publish(&reply.output).map_err(|_| EXISTS)
    };
    let committed = if let Some(selected) = &selection {
        selected.check(parent_id, &pin)?;
        selected.while_current(publish)?
    } else {
        publish()?
    };
    // Publication is the commit boundary. Do not retry, remove or report
    // cancellation after it, even if the owner disconnects during readback.
    let published =
        committed.and_then(|reader| check_reader(reader, stage_id, reply.output_bytes, None).ok());
    if let Some((reader, _)) = published.filter(|(_, hash)| *hash == reply.sha256) {
        reply.status = "verified";
        reply.reason = "Verified the published PNG and its decoded pixels.";
        if let Some(run) = req.run {
            // The writer is closed and the readback handle pins the final file.
            reply.reference = shelf::issue(&run, &reply, &folder, &reader);
        }
    } else {
        reply.status = "unconfirmed";
        reply.reason = "Publication is unconfirmed. Inspect the destination before retrying.";
    }
    Ok(reply)
}

fn available_name(output: PathBuf) -> Checked<PathBuf> {
    if !output
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(local::index_name)
    {
        return Err(REFUSED);
    }
    match local::open(&output, false, 1) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(output),
        _ => Err(EXISTS),
    }
}

fn execute() -> Checked<Reply> {
    let bad = "Expected one bounded WebP conversion request.";
    let mut line = Vec::new();
    io::stdin()
        .lock()
        .take(65_537)
        .read_until(b'\n', &mut line)
        .map_err(|_| bad)?;
    if line.len() > 65_536
        || line.last() != Some(&b'\n')
        || line.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{')
    {
        return Err(bad);
    }
    let request: Request = serde_json::from_slice(&line).map_err(|_| bad)?;
    let stop = Arc::new(AtomicBool::new(false));
    let disconnected = stop.clone();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = io::stdin().lock().read(&mut [0]);
            disconnected.store(true, Ordering::Release);
        })
        .map_err(|_| "Could not monitor cancellation.")?;
    let with_reference = request.action == "convert" && request.run.is_some();
    let mut reply = process(request, &stop).unwrap_or_else(failure);
    if with_reference {
        reply.reference.get_or_insert_with(String::new);
    }
    Ok(reply)
}

fn failure(reason: &'static str) -> Reply {
    Reply {
        status: "failed",
        reason,
        ..Default::default()
    }
}

pub(crate) fn run() -> crate::Result<()> {
    let reply = execute().unwrap_or_else(failure);
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, &reply)?;
    writeln!(output)?;
    output.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn webp() -> Vec<u8> {
        let mut bytes = vec![];
        image_webp::WebPEncoder::new(&mut bytes)
            .encode(
                &[10, 40, 80, 127, 45, 33, 99, 255],
                2,
                1,
                image_webp::ColorType::Rgba8,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn exact_pixels_and_alpha_survive_every_compression_setting() {
        let stop = AtomicBool::new(false);
        let mut source = webp();
        // An unset advisory bit must not discard the translucent pixel.
        source[24] &= !0x10;
        let mut image = Image::decode(source, WebpUse::Convert).unwrap();
        assert!(image.alpha);
        assert_eq!(image.pixels, [10, 40, 80, 127, 45, 33, 99, 255]);
        for level in [
            png::Compression::Fast,
            png::Compression::Balanced,
            png::Compression::High,
        ] {
            let mut out = vec![];
            image.encode(&mut out, level, &stop).unwrap();
            image.verify(Cursor::new(&out), &stop).unwrap();
            image.pixels[3] ^= 1;
            assert!(image.verify(Cursor::new(&out), &stop).is_err());
            image.pixels[3] ^= 1;
            out.pop();
            assert!(image.verify(Cursor::new(&out), &stop).is_err());
        }
    }

    #[test]
    fn embedded_profile_is_preview_only_and_cannot_hide_a_second_frame() {
        let original = webp();
        let mut tagged = original[..12].to_vec();
        tagged.extend_from_slice(b"VP8X\x0a\0\0\0");
        tagged.extend_from_slice(&[0x30, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
        let chunk = b"ICCP\x03\0\0\0abc\0";
        tagged.extend_from_slice(chunk);
        tagged.extend_from_slice(&original[12..]);
        let size = (tagged.len() as u32 - 8).to_le_bytes();
        tagged[4..8].copy_from_slice(&size);
        let image = Image::decode(tagged.clone(), WebpUse::Preview).unwrap();
        assert_eq!(image.pixels, [10, 40, 80, 127, 45, 33, 99, 255]);
        assert_eq!(
            Image::decode(tagged.clone(), WebpUse::Convert).err(),
            Some(META)
        );
        for flag in [0x10, 0x32, 0x34, 0x38, 0xb0] {
            tagged[20] = flag;
            assert!(Image::decode(tagged.clone(), WebpUse::Preview).is_err());
        }
        tagged[20] = 0x30;
        for (start, end, extra) in [
            (30, 30, &chunk[..]),
            (30, 42, &[][..]),
            (30, 42, &b"ICCP\0\0\0\0"[..]),
            (30, 42, &b"ICCP\xff\xff\xff\xff"[..]),
            (30, 42, &b"EXIF\x03\0\0\0abc\0"[..]),
            (42, 42, &original[12..]),
            (42, 42, &chunk[..]),
        ] {
            let mut bad = tagged.clone();
            bad.splice(start..end, extra.iter().copied());
            let size = (bad.len() as u32 - 8).to_le_bytes();
            bad[4..8].copy_from_slice(&size);
            assert!(Image::decode(bad, WebpUse::Preview).is_err());
        }
    }

    #[test]
    fn incompatible_headers_and_cancelled_encoding_are_refused() {
        let source = webp();
        let mut extended = source[..12].to_vec();
        extended.extend_from_slice(b"VP8X\x0a\0\0\0");
        extended.extend_from_slice(&[0x10, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
        extended.extend_from_slice(&source[12..]);
        let size = (extended.len() as u32 - 8).to_le_bytes();
        extended[4..8].copy_from_slice(&size);
        assert!(Image::decode(extended.clone(), WebpUse::Convert).is_ok());
        extended[24] = 2;
        assert!(inspect(&extended, WebpUse::Convert).is_err());
        extended[24] = 1;
        for flag in [2, 4, 8, 32] {
            extended[20] = flag;
            assert!(inspect(&extended, WebpUse::Convert).is_err());
        }
        let image = Image::decode(source, WebpUse::Convert).unwrap();
        assert_eq!(
            image.encode(io::sink(), png::Compression::Fast, &AtomicBool::new(true)),
            Err(CANCEL)
        );
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use std::io::{self, Cursor};

    struct Witness<'a> {
        remaining: usize,
        reads: usize,
        bytes: usize,
        stop: &'a AtomicBool,
        trigger: usize,
        fail: bool,
    }

    impl Read for Witness<'_> {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            self.reads += 1;
            if self.reads == self.trigger {
                self.stop.store(true, Ordering::Release);
                if self.fail {
                    return Err(io::Error::other("injected read fault"));
                }
            }
            let n = out.len().min(self.remaining).min(8192);
            out[..n].fill(42);
            self.remaining -= n;
            self.bytes += n;
            Ok(n)
        }
    }

    const BIG: usize = 8 * 1024 * 1024;
    fn witness(stop: &AtomicBool, len: usize, trigger: usize, fail: bool) -> Witness<'_> {
        Witness {
            remaining: len,
            reads: 0,
            bytes: 0,
            stop,
            trigger,
            fail,
        }
    }

    #[test]
    fn prepublication_source_read_stops_after_first_observed_chunk() {
        let stop = AtomicBool::new(false);
        let mut reader = witness(&stop, BIG, 1, false);
        assert_eq!(
            read_source(&mut reader, BIG as u64, &stop).err(),
            Some(CANCEL)
        );
        assert_eq!((reader.reads, reader.bytes), (1, 8192));
    }

    #[test]
    fn prepublication_readback_stops_even_under_partial_reads() {
        let stop = AtomicBool::new(false);
        let mut reader = witness(&stop, BIG, 1, false);
        assert_eq!(
            digest_with_stop(&mut reader, BIG as u64, Some(&stop)),
            Err(CANCEL)
        );
        assert_eq!((reader.reads, reader.bytes), (1, 8192));
    }

    #[test]
    fn already_cancelled_never_reads_before_commit() {
        let stop = AtomicBool::new(true);
        let mut source = witness(&stop, BIG, 0, false);
        assert_eq!(
            read_source(&mut source, BIG as u64, &stop).err(),
            Some(CANCEL)
        );
        assert_eq!(source.reads, 0);
        let mut output = witness(&stop, BIG, 0, false);
        assert_eq!(
            digest_with_stop(&mut output, BIG as u64, Some(&stop)),
            Err(CANCEL)
        );
        assert_eq!(output.reads, 0);
    }

    #[test]
    fn actual_io_error_is_not_masked_by_stop() {
        let stop = AtomicBool::new(false);
        let mut reader = witness(&stop, BIG, 1, true);
        assert_eq!(read_source(&mut reader, BIG as u64, &stop), Err(REFUSED));
        stop.store(false, Ordering::Release);
        let mut reader = witness(&stop, BIG, 1, true);
        assert_eq!(
            digest_with_stop(&mut reader, BIG as u64, Some(&stop)),
            Err(MISMATCH)
        );
    }

    #[test]
    fn after_publication_complete_digest_and_detect_corruption_despite_stop() {
        let stop = AtomicBool::new(false);
        let mut reader = witness(&stop, BIG, 1, false);
        let expected = format!("{:x}", Sha256::digest(vec![42; BIG]));
        assert_eq!(
            digest_with_stop(&mut reader, BIG as u64, None),
            Ok(expected)
        );
        assert_eq!(reader.bytes, BIG);
        let mut short = witness(&stop, BIG - 1, 0, false);
        assert_eq!(
            digest_with_stop(&mut short, BIG as u64, None),
            Err(MISMATCH)
        );
        let mut extra = witness(&stop, BIG + 1, 0, false);
        assert_eq!(
            digest_with_stop(&mut extra, BIG as u64, None),
            Err(MISMATCH)
        );
    }

    #[test]
    fn successful_source_and_readback_match_original_digest_and_length() {
        let stop = AtomicBool::new(false);
        for n in [1, 8192, 32767, 32768, 32769, BIG] {
            let raw = vec![42; n];
            let digest = format!("{:x}", Sha256::digest(&raw));
            assert_eq!(
                read_source(Cursor::new(&raw), n as u64, &stop),
                Ok((raw.clone(), digest.clone()))
            );
            assert_eq!(
                digest_with_stop(&mut Cursor::new(&raw), n as u64, Some(&stop)),
                Ok(digest)
            );
            assert_eq!(
                read_source(Cursor::new(&raw), n as u64 + 1, &stop),
                Err(STALE)
            );
            assert_eq!(
                read_source(Cursor::new(&raw), n as u64 - 1, &stop),
                Err(STALE)
            );
            assert_eq!(
                digest_with_stop(&mut Cursor::new(&raw), n as u64 + 1, Some(&stop)),
                Err(MISMATCH)
            );
            assert_eq!(
                digest_with_stop(&mut Cursor::new(&raw), n as u64 - 1, Some(&stop)),
                Err(MISMATCH)
            );
        }
    }

    #[test]
    fn stop_during_final_eof_probe_refuses_prepublication_read() {
        let stop = AtomicBool::new(false);
        let mut reader = witness(&stop, 8192, 2, false);
        assert_eq!(
            digest_with_stop(&mut reader, 8192, Some(&stop)),
            Err(CANCEL)
        );
        stop.store(false, Ordering::Release);
        let mut reader = witness(&stop, 8192, 2, false);
        assert_eq!(read_source(&mut reader, 8192, &stop), Err(CANCEL));
    }
}
