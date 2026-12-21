//! Approved static image transfers. Studio authorizes the selected document,
//! its same-origin currentSrc and destination. The native worker independently
//! restricts transport, publication and readback. It never uses browser cookies.
mod journal;
mod photo;
pub(crate) use photo::{check_decode_budget, decode_jpeg, image_buffer, valid_dimensions, MEMORY};
mod queue;
use crate::{local_files as scope, task_integrity};
use photo::Format;
pub(crate) use queue::{automatic::watch_page, command, MediaSelection, Publication};
use queue::{Queue, MAX_JOBS};
use reqwest::{header, Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::watch;
use windows::{core::PCWSTR, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};

const REQUEST_LIMIT: usize = 8192;
const BYTE_LIMIT: u64 = 8 * 1024 * 1024;
pub(crate) const PIXEL_LIMIT: u32 = 3840 * 2160;
const LEGACY_PIXELS: u32 = 8_000_000;
const UNSAFE_ATTRIBUTES: u32 = 0x400 | 0x1000 | 0x40000 | 0x400000;
const CANCEL: &str = "Download cancelled.";
const BELOW_MINIMUM: &str = "Below the rule's minimum file size.";
const ABOVE_MAXIMUM: &str = "Above the rule's maximum file size.";
const INVALID: &str =
    "Choose a static PNG, JPEG or WebP up to 8 MiB, 8,294,400 pixels (4K UHD) and 8,192 per side.";
const NETWORK: &str = "The image could not be retrieved directly.";
const COLLISION: &str = "Choose a new name. The destination already exists.";
const TARGET: &str = "Choose an accessible local folder and keep the original image format.";
const WRITE: &str = "The temporary image could not be saved or verified.";
type Checked<T> = Result<T, &'static str>;

// Only the approved watch can narrow the existing transfer ceiling.
// Manual and explicitly queued saves use the established limits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileFilter {
    min: u64,
    max: u64,
    #[serde(default)]
    skip_identical: bool,
}

impl Default for FileFilter {
    fn default() -> Self {
        Self {
            min: 1,
            max: BYTE_LIMIT,
            skip_identical: false,
        }
    }
}

impl FileFilter {
    fn unrestricted(&self) -> bool {
        *self == Self::default()
    }
    fn valid(self) -> bool {
        self.min > 0 && self.min <= self.max && self.max <= BYTE_LIMIT
    }
    fn label(self) -> String {
        let mut detail = if self.min > 1 || self.max < BYTE_LIMIT {
            format!(" · {}–{} bytes", self.min, self.max)
        } else {
            String::new()
        };
        if self.skip_identical {
            detail.push_str(" · skip identical copies in this watch");
        }
        detail
    }
    fn check(self, bytes: u64) -> Checked<()> {
        if bytes < self.min {
            Err(BELOW_MINIMUM)
        } else if bytes > self.max {
            Err(ABOVE_MAXIMUM)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    url: String,
    output: PathBuf,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct Reply {
    status: &'static str,
    bytes: u64,
    sha256: String,
    reason: &'static str,
}

impl Reply {
    fn failure(reason: &'static str) -> Self {
        Self {
            status: if reason == CANCEL {
                "cancelled"
            } else if matches!(reason, BELOW_MINIMUM | ABOVE_MAXIMUM) {
                "skipped"
            } else {
                "failed"
            },
            bytes: 0,
            sha256: String::new(),
            reason,
        }
    }
}

fn read_input<T: serde::de::DeserializeOwned>(
    input: impl BufRead,
    bad: &'static str,
) -> Checked<T> {
    let mut line = Vec::new();
    input
        .take(REQUEST_LIMIT as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| bad)?;
    if line.len() > REQUEST_LIMIT
        || line.last() != Some(&b'\n')
        || line.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{')
    {
        return Err(bad);
    }
    serde_json::from_slice(&line).map_err(|_| bad)
}

fn read_request(input: impl BufRead) -> Checked<Request> {
    let req: Request = read_input(input, "Invalid image save request.")?;
    req.source()?;
    Ok(req)
}

pub(crate) fn valid_candidate(url: &str) -> bool {
    source(url).is_ok()
}

fn source(value: &str) -> Checked<(Url, Format)> {
    // currentSrc is already an absolute, serialized URL. Refuse alternate
    // spellings of loopback, userinfo, local names and signed/query URLs.
    let bad = "Choose a direct public HTTPS image or an approved local test image.";
    if value.len() > 480 || value.contains(['?', '#', '\\']) || !value.is_ascii() {
        return Err(bad);
    }
    let url = Url::parse(value).map_err(|_| bad)?;
    let host = url.host_str().ok_or(bad)?;
    let name = url.path().rsplit('/').next().ok_or(bad)?;
    let format = Format::from_path(Path::new(name)).map_err(|_| bad)?;
    if value != url.as_str()
        || !url
            .path()
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'_' | b'.' | b'-'))
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(bad);
    }
    if url.scheme() == "http" && host == "127.0.0.1" && url.port().is_some_and(|p| p >= 1024) {
        return Ok((url, format));
    }
    let suffix = host.rsplit_once('.').ok_or(bad)?.1;
    if url.scheme() != "https"
        || url.port_or_known_default() != Some(443)
        || host.parse::<IpAddr>().is_ok()
        || host.len() > 253
        || suffix.len() < 2
        || !suffix.bytes().all(|c| c.is_ascii_alphabetic())
        || matches!(
            suffix,
            "local"
                | "localhost"
                | "lan"
                | "internal"
                | "test"
                | "invalid"
                | "example"
                | "onion"
                | "arpa"
                | "corp"
                | "home"
        )
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return Err(bad);
    }
    Ok((url, format))
}

fn public_ipv4(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 0, 0 | 2, _]
            | [192, 31, 196, _]
            | [192, 52, 193, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [192, 175, 48, _]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

fn pin(addresses: impl Iterator<Item = SocketAddr>) -> Checked<SocketAddr> {
    let mut selected = None;
    for address in addresses {
        // Never dial an IPv6 result or fall back to another DNS answer.
        let IpAddr::V4(ip) = address.ip() else {
            continue;
        };
        if address.port() != 443 || !public_ipv4(ip) {
            return Err(NETWORK);
        }
        selected.get_or_insert(address);
    }
    selected.ok_or(NETWORK)
}

fn check_headers(
    format: Format,
    status: StatusCode,
    headers: &header::HeaderMap,
    length: Option<u64>,
) -> Checked<()> {
    let mut types = headers.get_all(header::CONTENT_TYPE).iter();
    if status != StatusCode::OK
        || headers.contains_key(header::CONTENT_RANGE)
        || headers.contains_key(header::CONTENT_ENCODING)
        || !types
            .next()
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(format.mime().as_bytes()))
        || types.next().is_some()
        || length.is_some_and(|n| !(1..=BYTE_LIMIT).contains(&n))
    {
        return Err(INVALID);
    }
    Ok(())
}

async fn get(url: Url, format: Format) -> Checked<reqwest::Response> {
    let host = url.host_str().ok_or(NETWORK)?;
    let mut client = Client::builder()
        .http1_only()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(20));
    let remote = if url.scheme() == "https" {
        let address = pin(tokio::net::lookup_host((host, 443))
            .await
            .map_err(|_| NETWORK)?)?;
        client = client.resolve(host, address);
        address
    } else {
        SocketAddr::new(Ipv4Addr::LOCALHOST.into(), url.port().ok_or(NETWORK)?)
    };
    let response = client
        .build()
        .map_err(|_| NETWORK)?
        .get(url)
        .header(header::ACCEPT, format.mime())
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|_| NETWORK)?;
    if response.remote_addr() != Some(remote) {
        return Err(NETWORK);
    }
    check_headers(
        format,
        response.status(),
        response.headers(),
        response.content_length(),
    )?;
    Ok(response)
}

fn destination(path: &Path) -> Checked<(scope::Directory, PathBuf)> {
    let parent =
        scope::Directory::owned_parent(path.parent().ok_or(TARGET)?).map_err(|_| TARGET)?;
    parent
        .check_index_path(UNSAFE_ATTRIBUTES)
        .map_err(|_| TARGET)?;
    let (_, output) = scope::target(path).map_err(|_| TARGET)?;
    let name: Vec<_> = parent
        .path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut available = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(name.as_ptr()), Some(&mut available), None, None) }
        .map_err(|_| TARGET)?;
    if available < BYTE_LIMIT + 64 * 1024 {
        return Err("Free space is below the image staging budget.");
    }
    Ok((parent, output))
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
    drop(image);
    if !source.fill_buf().map_err(|_| INVALID)?.is_empty() {
        return Err(INVALID);
    }
    Ok(())
}

struct Witness {
    bytes: u64,
    sha256: String,
}

impl Witness {
    fn verify(&self, path: &Path, id: scope::FileIdentity) -> Checked<File> {
        // The separate reader shares all rights with the still-held writer.
        // The writer's share mode continues to deny writes and replacement.
        let file = scope::open(path, true, 7).map_err(|_| WRITE)?;
        self.verify_file(file, id)
    }

    fn verify_file(&self, file: File, id: scope::FileIdentity) -> Checked<File> {
        self.verify_while(file, id, || Ok(()))
    }

    fn verify_while(
        &self,
        mut file: File,
        id: scope::FileIdentity,
        check: impl Fn() -> Checked<()>,
    ) -> Checked<File> {
        check()?;
        let metadata = file.metadata().map_err(|_| WRITE)?;
        if metadata.file_attributes() & UNSAFE_ATTRIBUTES != 0
            || metadata.len() != self.bytes
            || scope::file_identity(&file).map_err(|_| WRITE)? != id
        {
            return Err(WRITE);
        }
        let mut hash = Sha256::new();
        let mut buf = [0; 32768];
        let mut left = self.bytes as usize;
        while left > 0 {
            check()?;
            let count = left.min(buf.len());
            file.read_exact(&mut buf[..count]).map_err(|_| WRITE)?;
            hash.update(&buf[..count]);
            left -= count;
        }
        check()?;
        if file.read(&mut [0]).map_err(|_| WRITE)? != 0
            || format!("{:x}", hash.finalize()) != self.sha256
        {
            return Err(WRITE);
        }
        file.rewind().map_err(|_| WRITE)?;
        Ok(file)
    }

    fn reply(self, status: &'static str, reason: &'static str) -> Reply {
        Reply {
            status,
            bytes: self.bytes,
            sha256: self.sha256,
            reason,
        }
    }
}

async fn save(
    journal: &journal::Journal,
    job: &queue::Job,
    stop: &watch::Receiver<()>,
    files: FileFilter,
) -> Checked<Reply> {
    let req = &job.request;
    let (url, format) = req.source()?;
    let (parent, output) = destination(&req.output)?;
    job.check_parent(&parent)?;
    active(stop)?;
    let mut response = get(url, format).await?;
    active(stop)?;
    let expected = response.content_length();
    // A header may rule an image out before staging. It cannot admit one.
    if let Some(bytes) = expected {
        files.check(bytes)?;
    }
    let scratch = output.with_file_name(format!(".reflex-media-{}.partial", job.id));
    let mut stage = scope::StagedFile::create(scratch).map_err(|_| WRITE)?;
    let identity = scope::file_identity(&stage.file).map_err(|_| WRITE)?;
    let mut hash = Sha256::new();
    let bytes = {
        let receive = async {
            let mut bytes = 0u64;
            while let Some(block) = response.chunk().await.map_err(|_| NETWORK)? {
                active(stop)?;
                bytes = bytes
                    .checked_add(block.len() as u64)
                    .filter(|n| *n <= BYTE_LIMIT)
                    .ok_or(INVALID)?;
                if bytes > files.max {
                    return Err(ABOVE_MAXIMUM);
                }
                stage.file.write_all(&block).map_err(|_| WRITE)?;
                hash.update(&block);
            }
            Ok::<_, &'static str>(bytes)
        };
        // Keep the original request in flight. A slow transfer advertises its
        // open file once. Status readers can then measure it without writes.
        tokio::pin!(receive);
        tokio::select! {
            biased;
            result = &mut receive => result?,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {
                queue::observe_transfer(journal, &job.id, identity, expected);
                receive.await?
            }
        }
    };
    if bytes == 0 || expected.is_some_and(|n| n != bytes) {
        return Err(INVALID);
    }
    active(stop)?;
    files.check(bytes)?;
    stage.file.sync_all().map_err(|_| WRITE)?;
    let witness = Witness {
        bytes,
        sha256: format!("{:x}", hash.finalize()),
    };
    let file = witness.verify(&stage.path, identity)?;
    req.check_image(file, stop)?;
    active(stop)?;
    // Inspect an existing name only on the exact authorized path. Never
    // hydrate offline cloud files, replace a collision or follow a reparse point.
    match scope::open(&output, false, 1) {
        Ok(pin) => {
            let metadata = pin.metadata().map_err(|_| COLLISION)?;
            if metadata.file_attributes() & UNSAFE_ATTRIBUTES != 0 || metadata.len() != bytes {
                return Err(COLLISION);
            }
            let existing = scope::file_identity(&pin).map_err(|_| COLLISION)?;
            let file = scope::open_for_readback(&output).map_err(|_| COLLISION)?;
            witness.verify_file(file, existing).map_err(|_| COLLISION)?;
            active(stop)?;
            return Ok(witness.reply("duplicate", "An identical image already exists."));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(COLLISION),
    }
    active(stop)?;
    if files.skip_identical && queue::same_watch_copy(journal, job, &witness, stop)? {
        return Ok(witness.reply(
            "duplicate",
            "Same bytes verified in this watch. No additional file saved.",
        ));
    }
    queue::seal(journal, &job.id, identity, &witness)?;
    queue::publish(journal, &job.id, &mut stage, &output, stop)?;
    // No cancellation point after publication. Account for the effect even
    // if the caller disconnected while Windows was completing the rename.
    if witness.verify(&output, identity).is_err() {
        let mut reply =
            Reply::failure("Publication is unconfirmed. Inspect the destination before retrying.");
        reply.status = "unconfirmed";
        return Ok(reply);
    }
    Ok(witness.reply("verified", "Saved and verified the selected image."))
}

fn execute() -> Checked<Reply> {
    let req = read_request(io::stdin().lock())?;
    let (signal, stop) = watch::channel(());
    let mut disconnected = stop.clone();
    // Closing stdin or sending any further byte revokes outstanding work.
    // The command is a single-use child process, never a resident worker.
    std::thread::Builder::new()
        .spawn(move || {
            let _ = io::stdin().lock().read(&mut [0u8; 1]);
            let _ = signal.send(());
        })
        .map_err(|_| "Could not monitor cancellation.")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Could not start the download worker.")?;
    active(&stop)?;
    let journal = journal::Journal::open()?;
    let (_lease, job) = queue::manual(&journal, req)?;
    let reply = runtime.block_on(async {
        tokio::select! {
            biased;
            _ = disconnected.changed() => Err(CANCEL),
            _ = tokio::time::sleep(Duration::from_secs(30)) => Err("Image download timed out."),
            result = save(&journal, &job, &stop, FileFilter::default()) => result,
        }
    });
    runtime.shutdown_timeout(Duration::from_millis(100));
    Ok(queue::finish(&journal, &job.id, reply).unwrap_or_else(|_| {
        let mut reply =
            Reply::failure("Receipt unavailable. Check interrupted saves before retrying.");
        reply.status = "unconfirmed";
        reply
    }))
}

fn run() -> crate::Result<()> {
    let reply = execute().unwrap_or_else(Reply::failure);
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &reply)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn only_direct_image_sources_and_explicit_owned_loopback_ports() {
        for url in [
            "https://img.example.org/image-1.0.PNG",
            "https://img.example.org/photo.JPG",
            "https://img.example.org/photo.jpeg",
            "https://img.example.org/pic.WeBp",
            "http://127.0.0.1:1024/assets/a_b.png",
        ] {
            assert!(valid_candidate(url), "{url}");
        }
        for url in [
            "http://example.org/a.png",
            "http://127.0.0.1:80/a.png",
            "http://127.1:8080/a.png",
            "http://127.0.0.1/a.png",
            "http://localhost:9000/a.png",
            "https://127.0.0.1/a.png",
            "https://[::1]/a.png",
            "https://8.8.8.8/a.png",
            "https://host.local/a.png",
            "https://host.example.org:8000/a.png",
            "https://user@img.example.org/a.png",
            "https://img.example.org/a.png?x=1",
            "https://img.example.org/a.png#part",
            "https://img.example.org/a%2Fb.png",
            "https://img.example.org/a/../b.png",
            "https://img.example.org/a.png.exe",
            "https://img.example.org/a.gif",
            "https://img.example.org/a.jpg/",
            "https://img.example.org/a.webp?key=private",
            "data:image/png;base64,",
        ] {
            assert!(!valid_candidate(url), "{url}");
        }
        assert!(!valid_candidate(&format!(
            "https://example.org/{}.png",
            "x".repeat(480)
        )));
    }

    #[test]
    fn public_dns_requires_a_pinned_public_ipv4_and_refuses_mixed_answers() {
        let public: SocketAddr = "8.8.8.8:443".parse().unwrap();
        assert_eq!(pin([public].into_iter()).unwrap(), public);
        for address in [
            "10.1.1.1:443",
            "127.0.0.1:443",
            "100.64.10.11:443",
            "172.31.0.1:443",
            "169.254.169.254:443",
            "192.0.2.1:443",
            "192.168.1.3:443",
            "198.18.1.2:443",
            "203.0.113.1:443",
            "224.0.0.1:443",
            "255.255.255.255:443",
            "8.8.4.4:80",
        ] {
            assert!(pin([public, address.parse().unwrap()].into_iter()).is_err());
        }
        assert!(pin(["[::1]:443".parse().unwrap()].into_iter()).is_err());
    }

    #[test]
    fn only_complete_single_type_responses_matching_the_image_format_under_the_cap() {
        let mut headers = header::HeaderMap::new();
        for expected in [Format::Jpeg, Format::Webp, Format::Png] {
            headers.insert(
                header::CONTENT_TYPE,
                header::HeaderValue::from_static(expected.mime()),
            );
            for claimed in [Format::Jpeg, Format::Webp, Format::Png] {
                assert_eq!(
                    check_headers(claimed, StatusCode::OK, &headers, Some(123)).is_ok(),
                    claimed == expected
                );
            }
        }
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("image/png"),
        );
        assert!(check_headers(Format::Png, StatusCode::OK, &headers, None).is_ok());
        assert!(check_headers(Format::Png, StatusCode::OK, &headers, Some(BYTE_LIMIT)).is_ok());
        assert!(
            check_headers(Format::Png, StatusCode::OK, &headers, Some(BYTE_LIMIT + 1)).is_err()
        );
        assert!(check_headers(Format::Png, StatusCode::FOUND, &headers, Some(123)).is_err());
        assert!(check_headers(
            Format::Png,
            StatusCode::PARTIAL_CONTENT,
            &headers,
            Some(123)
        )
        .is_err());
        headers.append(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("image/png"),
        );
        assert!(check_headers(Format::Png, StatusCode::OK, &headers, None).is_err());
        headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("text/html"),
        );
        assert!(check_headers(Format::Png, StatusCode::OK, &headers, None).is_err());
    }

    #[test]
    fn request_limits_and_strict_shape() {
        let valid = r#"{"url":"https://example.org/a.png","output":"C:\\tmp\\a.png","width":4000,"height":2000}"#;
        assert!(read_request(format!("{valid}\n").as_bytes()).is_ok());
        let uhd = valid.replace("4000", "3840").replace("2000", "2160");
        assert!(read_request(format!("{uhd}\n").as_bytes()).is_ok());
        assert!(read_request(valid.as_bytes()).is_err());
        let alias = valid
            .replacen("a.png", "x.JPEG", 1)
            .replace("a.png", "x.jpg");
        assert!(read_request(format!("{alias}\n").as_bytes()).is_ok());
        for malformed in [
            uhd.replace("3840", "3841"),
            valid.replace("2000", "0"),
            valid.replace("4000", "8193"),
            valid.replace("a.png", "a.exe"),
            valid.replacen("a.png", "a.jpg", 1),
            valid.replacen("a.png", "a.webp", 1),
            valid.replace("4000", r#"4000,"extra":0"#),
            valid.replace("4000", r#"4000,"width":1"#),
            format!("{:width$}{valid}", "", width = REQUEST_LIMIT),
        ] {
            assert!(read_request(format!("{malformed}\n").as_bytes()).is_err());
        }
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
}
