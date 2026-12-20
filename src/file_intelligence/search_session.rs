use super::{
    check_preview, decode_preview, search_preview_request, store, windows, Json, Result,
    MAX_PREVIEW_BYTES, PREVIEW_TIMEOUT,
};
use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::os::windows::io::AsHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const REQUEST_LIMIT: usize = 64 * 1024;
const ERROR_LIMIT: usize = 1024;
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

struct Frame {
    tag: u8,
    body: Vec<u8>,
}

struct Writer {
    send: mpsc::SyncSender<Frame>,
    complete: mpsc::Receiver<io::Result<()>>,
}

impl Writer {
    fn new(mut pipe: File, admitting: Arc<AtomicBool>) -> io::Result<Self> {
        let (send, frames) = mpsc::sync_channel::<Frame>(1);
        let (done, complete) = mpsc::sync_channel(1);
        std::thread::Builder::new().spawn(move || {
            while let Ok(frame) = frames.recv() {
                let mut header = [0; 5];
                header[0] = frame.tag;
                header[1..].copy_from_slice(&(frame.body.len() as u32).to_le_bytes());
                let result = pipe.write_all(&header).and_then(|()| {
                    if frame.tag != b'P' {
                        // The terminal write owns no SQLite state. Permit the
                        // next request to arrive as the client reads this reply.
                        admitting.store(true, Ordering::Release);
                    }
                    pipe.write_all(&frame.body).and_then(|()| pipe.flush())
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
        check_preview(disconnected, deadline)?;
        self.send
            .try_send(frame)
            .map_err(|_| "File search session could not publish its response")?;
        loop {
            check_preview(disconnected, deadline)?;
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

fn receive(input: &mut impl Read, admitting: &AtomicBool) -> io::Result<Option<Vec<u8>>> {
    let mut size = [0; 4];
    match input.read_exact(&mut size[..1]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        result => result?,
    }
    if !admitting.swap(false, Ordering::AcqRel) {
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

fn run_search(
    input: &[u8],
    writer: &Writer,
    disconnected: &Arc<AtomicBool>,
    deadline: Instant,
) -> Result<()> {
    let mut delivery = Ok(());
    let result = (|| {
        let query = decode_preview(input)?;
        let path = store::existing_path()?.ok_or("The selected index is unavailable.")?;
        let (directory, _database_pin, mut db) = store::open_read_only(&path)?;
        windows::canonical_scope(&directory)?;
        search_preview_request(&mut db, query, disconnected, deadline, &mut |page: Json| {
            let body = serde_json::to_vec(&page)?;
            if body.len() <= MAX_PREVIEW_BYTES {
                delivery = writer.send(Frame { tag: b'P', body }, disconnected, deadline);
            }
            if delivery.is_err() {
                return Err("File search session could not publish its first page".into());
            }
            Ok(())
        })
    })();
    // Never attempt another write after a possibly partial frame. All SQLite
    // resources, including the snapshot and file pins, were released above.
    delivery?;
    check_preview(disconnected, deadline)?;
    let result = result.and_then(|page| {
        let body = serde_json::to_vec(&page)?;
        if body.len() > MAX_PREVIEW_BYTES {
            return Err("The file index response exceeded the size limit".into());
        }
        Ok(Frame { tag: b'F', body })
    });
    let frame = result.unwrap_or_else(|error| {
        let mut diagnostic = error.to_string();
        if diagnostic.is_empty() {
            diagnostic.push_str("File search session failed");
        }
        diagnostic.truncate(diagnostic.floor_char_boundary(ERROR_LIMIT));
        Frame {
            tag: b'E',
            body: diagnostic.into_bytes(),
        }
    });
    writer.send(frame, disconnected, deadline)
}

pub(super) fn run() -> Result<()> {
    let input = File::from(io::stdin().as_handle().try_clone_to_owned()?);
    // Write directly to the redirected handle. A blocked stdout write must
    // never hold the Rust runtime's global stdout lock during process exit.
    let output = File::from(io::stdout().as_handle().try_clone_to_owned()?);
    let admitting = Arc::new(AtomicBool::new(true));
    let disconnected = Arc::new(AtomicBool::new(false));
    let ended = disconnected.clone();
    let writer = Writer::new(output, admitting.clone())?;
    let (incoming, requests) = mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let mut input = BufReader::new(input);
        loop {
            let next = receive(&mut input, &admitting);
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
                let deadline = Instant::now() + PREVIEW_TIMEOUT;
                check_preview(&disconnected, deadline)?;
                run_search(&input, &writer, &disconnected, deadline)?;
            }
            Ok(Ok(None)) | Err(_) => return Ok(()),
            Ok(Err(error)) => return Err(error.into()),
        }
    }
}
