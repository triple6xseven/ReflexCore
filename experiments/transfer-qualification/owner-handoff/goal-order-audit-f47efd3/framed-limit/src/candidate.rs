//! Shared request/reply transport. The storage adapters own their transactions
//! and snapshots; only this module owns the stdin/stdout pipes and framing.
use serde_json::Value as Json;
use std::io::{self, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const REQUEST_LIMIT: usize = 64 * 1024;
pub(super) const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const ERROR_LIMIT: usize = 1024;
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const QUERY_TIMEOUT: Duration = Duration::from_secs(12);

pub(super) fn check(cancel: &AtomicBool, deadline: Instant) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "File search cancelled",
        ));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "File search exceeded its time limit",
        ));
    }
    Ok(())
}

/// Keep the two existing oversized-response contracts explicit. SQLite's
/// preview is optional and its terminal errors are recoverable; the native
/// standalone benchmark historically treats an oversized frame as fatal.
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // Each executable selects one policy in non-test builds.
pub(super) enum Oversize {
    Recover,
    Retire,
}

// Stop JSON serialization at the same limit as the wire frame. In
// particular, an oversized optional preview must not first allocate and
// serialize its complete (discarded) body.
fn bounded_json(value: &impl serde::Serialize) -> Result<Option<Vec<u8>>> {
    struct Body {
        bytes: Vec<u8>,
        overflow: bool,
    }

    impl Write for Body {
        fn write(&mut self, input: &[u8]) -> io::Result<usize> {
            if self.overflow || input.len() > RESPONSE_LIMIT - self.bytes.len() {
                self.overflow = true;
                return Err(io::Error::other("File search response exceeds body limit"));
            }
            let required = self.bytes.len() + input.len();
            if required > self.bytes.capacity() {
                // Geometric growth, capped at the frame limit, avoids both
                // repeated exact reallocations and an oversized growth request.
                let capacity = self
                    .bytes
                    .capacity()
                    .saturating_mul(2)
                    .max(required)
                    .min(RESPONSE_LIMIT);
                self.bytes
                    .try_reserve_exact(capacity - self.bytes.len())
                    .map_err(io::Error::other)?;
            }
            self.bytes.extend_from_slice(input);
            Ok(input.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut body = Body {
        bytes: Vec::with_capacity(128),
        overflow: false,
    };
    let serialized = serde_json::to_writer(&mut body, value);
    if body.overflow {
        return Ok(None);
    }
    serialized?;
    Ok(Some(body.bytes))
}

#[derive(Debug)]
struct Frame {
    tag: u8,
    body: Vec<u8>,
}

impl Frame {
    fn first(page: &Json) -> Result<Option<Self>> {
        // Oversize is not a partial write. The explicit backend policy
        // decides whether to suppress the preview or retire the connection.
        Ok(bounded_json(page)?.map(|body| Self { tag: b'P', body }))
    }

    fn final_page(page: &impl serde::Serialize, oversize: Oversize) -> Result<Self> {
        let Some(body) = bounded_json(page)? else {
            return Err(match oversize {
                Oversize::Recover => "The file index response exceeded the size limit",
                Oversize::Retire => "Invalid response length",
            }
            .into());
        };
        Ok(Self { tag: b'F', body })
    }

    fn terminal(result: Result<Json>) -> Self {
        result
            .and_then(|page| Self::final_page(&page, Oversize::Recover))
            .unwrap_or_else(|error| {
                let mut diagnostic = error.to_string();
                if diagnostic.is_empty() {
                    diagnostic.push_str("File search session failed");
                }
                diagnostic.truncate(diagnostic.floor_char_boundary(ERROR_LIMIT));
                Self {
                    tag: b'E',
                    body: diagnostic.into_bytes(),
                }
            })
    }

    fn write_to(self, output: &mut impl Write, on_header: impl FnOnce()) -> io::Result<()> {
        let mut header = [self.tag; 5];
        header[1..].copy_from_slice(&(self.body.len() as u32).to_le_bytes());
        output.write_all(&header)?;
        on_header();
        output.write_all(&self.body)?;
        output.flush()
    }
}

// One-shot native FIDX commands also use the same terminal frame encoding,
// without starting a persistent session or adding an EOF listener.
#[allow(dead_code)]
pub(super) fn write_final(output: &mut impl Write, page: &impl serde::Serialize) -> Result<()> {
    Ok(Frame::final_page(page, Oversize::Retire)?.write_to(output, || {})?)
}

struct Writer {
    send: mpsc::SyncSender<Frame>,
    complete: mpsc::Receiver<io::Result<()>>,
}

impl Writer {
    fn new(mut pipe: impl Write + Send + 'static, admitting: Arc<AtomicBool>) -> io::Result<Self> {
        let (send, frames) = mpsc::sync_channel::<Frame>(1);
        let (done, complete) = mpsc::sync_channel(1);
        std::thread::Builder::new().spawn(move || {
            while let Ok(frame) = frames.recv() {
                let terminal = frame.tag != b'P';
                let result = frame.write_to(&mut pipe, || {
                    if terminal {
                        // Only the terminal header admits the next request.
                        // The terminal write owns no per-request storage state.
                        admitting.store(true, Ordering::Release);
                    }
                });
                let failed = result.is_err();
                if done.send(result).is_err() || failed {
                    break;
                }
            }
        })?;
        Ok(Self { send, complete })
    }

    fn send(&self, frame: Frame, disconnected: &AtomicBool, deadline: Instant) -> Result<()> {
        check(disconnected, deadline)?;
        self.send
            .try_send(frame)
            .map_err(|_| "File search session could not publish its response")?;
        loop {
            check(disconnected, deadline)?;
            match self.complete.recv_timeout(Duration::from_millis(25)) {
                Ok(result) => return Ok(result?),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("File search session lost its output pipe".into());
                }
            }
        }
    }
}

pub(super) fn receive(
    input: &mut impl Read,
    admitting: Option<&AtomicBool>,
) -> io::Result<Option<Vec<u8>>> {
    let mut size = [0; 4];
    match input.read_exact(&mut size[..1]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        result => result?,
    }
    if admitting.is_some_and(|gate| !gate.swap(false, Ordering::AcqRel)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File search session received another request before the terminal response",
        ));
    }
    input.read_exact(&mut size[1..])?;
    let len = u32::from_le_bytes(size) as usize;
    if len == 0 || len > REQUEST_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File search session request is outside the frame limit",
        ));
    }
    let mut request = vec![0; len];
    input.read_exact(&mut request)?;
    Ok(Some(request))
}

type Publish<'a> = dyn FnMut(&Json) -> Result<()> + 'a;

fn execute(
    input: &[u8],
    writer: &Writer,
    disconnected: &Arc<AtomicBool>,
    deadline: Instant,
    oversize: Oversize,
    search: impl FnOnce(&[u8], &Arc<AtomicBool>, Instant, &mut Publish<'_>) -> Result<Json>,
) -> Result<()> {
    let mut delivery = Ok(());
    let result = search(input, disconnected, deadline, &mut |page| {
        match Frame::first(page)? {
            Some(frame) => delivery = writer.send(frame, disconnected, deadline),
            None if oversize == Oversize::Retire => {
                delivery = Err("Invalid response length".into());
            }
            None => {}
        }
        if delivery.is_err() {
            return Err("File search session could not publish its first page".into());
        }
        Ok(())
    });
    // Never attempt another write after a possibly partial frame (or an
    // oversized native preview). Request-owned storage is already released.
    delivery?;
    check(disconnected, deadline)?;
    let terminal = match result {
        Ok(page) if oversize == Oversize::Retire => Frame::final_page(&page, oversize)?,
        other => Frame::terminal(other),
    };
    writer.send(terminal, disconnected, deadline)
}

fn serve(
    input: impl Read + Send + 'static,
    output: impl Write + Send + 'static,
    oversize: Oversize,
    mut search: impl FnMut(&[u8], &Arc<AtomicBool>, Instant, &mut Publish<'_>) -> Result<Json>,
) -> Result<()> {
    let admitting = Arc::new(AtomicBool::new(true));
    let disconnected = Arc::new(AtomicBool::new(false));
    let ended = disconnected.clone();
    let writer = Writer::new(output, admitting.clone())?;
    let (incoming, requests) = mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let mut input = BufReader::new(input);
        loop {
            let next = receive(&mut input, Some(&admitting));
            let terminal = !matches!(&next, Ok(Some(_)));
            if terminal {
                ended.store(true, Ordering::Release);
            }
            if incoming.try_send(next).is_err() || terminal {
                break;
            }
        }
        ended.store(true, Ordering::Release);
    })?;
    loop {
        match requests.recv_timeout(IDLE_TIMEOUT) {
            Ok(Ok(Some(input))) => {
                let deadline = Instant::now() + QUERY_TIMEOUT;
                check(&disconnected, deadline)?;
                execute(
                    &input,
                    &writer,
                    &disconnected,
                    deadline,
                    oversize,
                    &mut search,
                )?;
            }
            Ok(Ok(None)) | Err(_) => return Ok(()),
            Ok(Err(error)) => return Err(error.into()),
        }
    }
}

#[cfg(windows)]
pub(super) fn run(
    oversize: Oversize,
    search: impl FnMut(&[u8], &Arc<AtomicBool>, Instant, &mut Publish<'_>) -> Result<Json>,
) -> Result<()> {
    use std::{fs::File, os::windows::io::AsHandle};

    let input = File::from(io::stdin().as_handle().try_clone_to_owned()?);
    // A blocked write cannot hold Rust's global stdout lock at process exit.
    let output = File::from(io::stdout().as_handle().try_clone_to_owned()?);
    serve(input, output, oversize, search)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{io::Cursor, mem};

    fn request(body: &[u8]) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
        bytes.extend(body);
        bytes
    }

    fn encoded(frame: Frame) -> Vec<u8> {
        let mut bytes = Vec::new();
        frame.write_to(&mut bytes, || {}).unwrap();
        bytes
    }

    fn expected(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![tag];
        bytes.extend(request(body));
        bytes
    }

    #[test]
    fn exact_framing_and_limits_are_independent_of_the_backend() {
        let page = json!({"query_id": 41, "rows": ["résumé", "另"]});
        let body = serde_json::to_vec(&page).unwrap();
        assert_eq!(
            encoded(Frame::first(&page).unwrap().unwrap()),
            expected(b'P', &body)
        );
        assert_eq!(encoded(Frame::terminal(Ok(page))), expected(b'F', &body));
        let unicode_error = "a".repeat(ERROR_LIMIT - 1) + "é";
        assert_eq!(
            encoded(Frame::terminal(Err(unicode_error.into()))),
            expected(b'E', &vec![b'a'; ERROR_LIMIT - 1])
        );
        assert_eq!(
            encoded(Frame::terminal(Err("".into()))),
            expected(b'E', b"File search session failed")
        );
        let within = Json::String("x".repeat(RESPONSE_LIMIT - 2));
        assert_eq!(
            Frame::first(&within).unwrap().unwrap().body.len(),
            RESPONSE_LIMIT
        );
        let oversize = Json::String("x".repeat(RESPONSE_LIMIT - 1));
        assert!(Frame::first(&oversize).unwrap().is_none());
        assert_eq!(Frame::terminal(Ok(oversize)).tag, b'E');
        let mut output = Vec::new();
        write_final(&mut output, &41).unwrap();
        assert_eq!(output, expected(b'F', b"41"));
    }

    #[test]
    fn oversized_body_stops_serializing_at_frame_limit() {
        use serde::ser::{SerializeSeq, Serializer};
        use std::cell::Cell;

        struct Counted<'a> {
            visits: &'a Cell<usize>,
            chunk: &'a str,
        }
        impl serde::Serialize for Counted<'_> {
            fn serialize<S: Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                let mut sequence = serializer.serialize_seq(Some(64))?;
                for _ in 0..64 {
                    self.visits.set(self.visits.get() + 1);
                    sequence.serialize_element(self.chunk)?;
                }
                sequence.end()
            }
        }

        // A 16 MiB logical response is refused during serialization, not after
        // every element was materialized into a discarded response body.
        let chunk = "x".repeat(256 * 1024);
        for (policy, expected) in [
            (
                Oversize::Recover,
                "The file index response exceeded the size limit",
            ),
            (Oversize::Retire, "Invalid response length"),
        ] {
            let visits = Cell::new(0);
            let page = Counted {
                visits: &visits,
                chunk: &chunk,
            };
            assert_eq!(
                Frame::final_page(&page, policy).unwrap_err().to_string(),
                expected
            );
            assert_eq!(visits.get(), RESPONSE_LIMIT / chunk.len());
        }
    }

    #[test]
    fn admission_refuses_pipeline_and_rejects_bad_requests_before_allocating() {
        let gate = AtomicBool::new(true);
        assert_eq!(
            receive(&mut Cursor::new(request(b"{}")), Some(&gate)).unwrap(),
            Some(b"{}".to_vec())
        );
        assert!(!gate.load(Ordering::Acquire));
        assert!(receive(&mut Cursor::new(request(b"{}")), Some(&gate)).is_err());
        assert!(receive(&mut Cursor::new([]), None).unwrap().is_none());
        for malformed in [
            vec![1],
            vec![1, 0, 0, 0],
            vec![0; 4],
            ((REQUEST_LIMIT + 1) as u32).to_le_bytes().to_vec(),
        ] {
            assert!(receive(&mut Cursor::new(malformed), None).is_err());
        }
        let max = vec![b'x'; REQUEST_LIMIT];
        assert_eq!(
            receive(&mut Cursor::new(request(&max)), None).unwrap(),
            Some(max)
        );
    }

    struct ChannelInput(mpsc::Receiver<Vec<u8>>, Cursor<Vec<u8>>);
    impl Read for ChannelInput {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            loop {
                let read = self.1.read(buf)?;
                if read != 0 || buf.is_empty() {
                    return Ok(read);
                }
                let Ok(bytes) = self.0.recv() else {
                    return Ok(0);
                };
                self.1 = Cursor::new(bytes);
            }
        }
    }

    struct ChannelOutput(mpsc::Sender<Vec<u8>>);
    impl Write for ChannelOutput {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.send(buf.to_owned()).map_err(io::Error::other)?;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn read_response(frames: &mpsc::Receiver<Vec<u8>>) -> (u8, Vec<u8>) {
        let header = frames.recv_timeout(Duration::from_secs(3)).unwrap();
        let body = frames.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(header.len(), 5);
        assert_eq!(
            u32::from_le_bytes(header[1..].try_into().unwrap()) as usize,
            body.len()
        );
        (header[0], body)
    }

    #[test]
    fn live_session_orders_pages_counts_errors_and_recovers_after_oversize() {
        for oversize in [Oversize::Recover, Oversize::Retire] {
            let (requests, input) = mpsc::channel();
            let (output, frames) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                serve(
                    ChannelInput(input, Cursor::new(Vec::new())),
                    ChannelOutput(output),
                    oversize,
                    |bytes, _, _, publish| match bytes {
                        b"bad" => Err("Invalid fixture request".into()),
                        b"large" => {
                            let page = Json::String("x".repeat(RESPONSE_LIMIT));
                            publish(&page)?;
                            Ok(page)
                        }
                        _ => {
                            publish(&json!({"rows":[1]}))?;
                            Ok(json!({"rows":[1],"total":3}))
                        }
                    },
                )
                .unwrap()
            });
            for input in [b"ok".as_slice(), b"bad", b"large", b"ok"] {
                if input == b"large" && oversize == Oversize::Retire {
                    continue;
                }
                requests.send(request(input)).unwrap();
                let (tag, body) = read_response(&frames);
                if input == b"ok" {
                    assert_eq!((tag, body), (b'P', br#"{"rows":[1]}"#.to_vec()));
                    assert_eq!(
                        read_response(&frames),
                        (b'F', br#"{"rows":[1],"total":3}"#.to_vec())
                    );
                } else {
                    assert_eq!(tag, b'E');
                    assert_eq!(
                        body,
                        if input == b"bad" {
                            b"Invalid fixture request".to_vec()
                        } else {
                            b"The file index response exceeded the size limit".to_vec()
                        }
                    );
                }
            }
            drop(requests);
            worker.join().unwrap();
        }
    }

    #[test]
    fn native_oversize_preview_and_terminal_still_retire_without_error_frame() {
        for terminal in [false, true] {
            let (requests, input) = mpsc::channel();
            let (output, frames) = mpsc::channel();
            let (done, finished) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                let result = serve(
                    ChannelInput(input, Cursor::new(Vec::new())),
                    ChannelOutput(output),
                    Oversize::Retire,
                    |_, _, _, publish| {
                        let over_budget = Json::String("x".repeat(RESPONSE_LIMIT));
                        if terminal {
                            publish(&json!({"rows":[1]}))?;
                        } else {
                            publish(&over_budget)?;
                        }
                        Ok(over_budget)
                    },
                );
                done.send(result.unwrap_err().to_string()).unwrap();
            });
            requests.send(request(b"oversize")).unwrap();
            if terminal {
                assert_eq!(read_response(&frames), (b'P', br#"{"rows":[1]}"#.to_vec()));
            }
            assert_eq!(
                finished.recv_timeout(Duration::from_secs(3)).unwrap(),
                "Invalid response length"
            );
            // Writer and reader channels close; no misleading E/F can follow.
            assert!(matches!(
                frames.recv_timeout(Duration::from_secs(3)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
            drop(requests);
            worker.join().unwrap();
        }
    }

    struct BlockedOutput {
        // Signals the first write and blocks it until the test releases it.
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }

    impl Write for BlockedOutput {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.entered.send(()).map_err(io::Error::other)?;
            self.release.recv().map_err(io::Error::other)?;
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "Fixture write failed",
            ))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct ReleaseWitness(Option<mpsc::Sender<()>>);
    impl Drop for ReleaseWitness {
        fn drop(&mut self) {
            if let Some(done) = self.0.take() {
                let _ = done.send(());
            }
        }
    }

    #[test]
    fn disconnect_and_pipeline_abort_blocked_writer_and_drop_request_resources() {
        for pipeline in [false, true] {
            let (requests, input) = mpsc::channel();
            let (entered, writing) = mpsc::channel();
            let (release, blocked) = mpsc::channel();
            let (drop_notice, released) = mpsc::channel();
            let (done, finished) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                let result = serve(
                    ChannelInput(input, Cursor::new(Vec::new())),
                    BlockedOutput {
                        entered,
                        release: blocked,
                    },
                    Oversize::Recover,
                    |_, _, _, publish| {
                        let _fixture_reader = ReleaseWitness(Some(drop_notice.clone()));
                        publish(&json!({"rows":[1]}))?;
                        Ok(json!({"total":1}))
                    },
                );
                let _ = done.send(result.is_err());
            });
            requests.send(request(b"first")).unwrap();
            writing.recv_timeout(Duration::from_secs(3)).unwrap();
            if pipeline {
                requests.send(request(b"second")).unwrap();
            } else {
                drop(requests);
            }
            // The request owner exits before the output writer is unblocked.
            released.recv_timeout(Duration::from_secs(3)).unwrap();
            assert!(finished.recv_timeout(Duration::from_secs(3)).unwrap());
            release.send(()).unwrap();
            worker.join().unwrap();
        }
    }

    #[test]
    fn one_deadline_covers_partial_and_terminal_write_without_retries() {
        for terminal in [false, true] {
            let cancelled = Arc::new(AtomicBool::new(false));
            let (entered, writing) = mpsc::channel();
            let (release, blocked) = mpsc::channel();
            let writer = Writer::new(
                BlockedOutput {
                    entered,
                    release: blocked,
                },
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            let (done, finished) = mpsc::channel();
            let worker = std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_millis(700);
                let result = execute(
                    b"ok",
                    &writer,
                    &cancelled,
                    deadline,
                    Oversize::Recover,
                    |_, _, _, publish| {
                        if !terminal {
                            publish(&json!({"rows":[1]}))?;
                        }
                        Ok(json!({"total":1}))
                    },
                );
                done.send(result.unwrap_err().to_string()).unwrap();
            });
            writing.recv_timeout(Duration::from_secs(3)).unwrap();
            assert!(
                finished
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap()
                    .contains("time limit")
            );
            release.send(()).unwrap();
            worker.join().unwrap();
        }
    }

    struct PartialFailure {
        sink: Arc<std::sync::Mutex<Vec<u8>>>,
        remaining: usize,
    }
    impl Write for PartialFailure {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "injected short write",
                ));
            }
            let len = bytes.len().min(self.remaining);
            self.remaining -= len;
            self.sink.lock().unwrap().extend_from_slice(&bytes[..len]);
            Ok(len)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn partial_frame_is_never_followed_by_terminal_or_error() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let sink = Arc::new(std::sync::Mutex::new(Vec::new()));
        let writer = Writer::new(
            PartialFailure {
                sink: sink.clone(),
                remaining: 7,
            },
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let result = execute(
            b"ok",
            &writer,
            &cancelled,
            Instant::now() + Duration::from_secs(3),
            Oversize::Recover,
            |_, _, _, publish| {
                publish(&json!({"rows":[1]}))?;
                Ok(json!({"total":1}))
            },
        );
        assert!(result.is_err());
        let bytes = mem::take(&mut *sink.lock().unwrap());
        assert_eq!(bytes, expected(b'P', br#"{"rows":[1]}"#)[..7]);
    }
}
