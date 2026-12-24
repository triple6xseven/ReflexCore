//! Experiment only. Serial read-only preview requests, no resident model,
//! no cache, no publication/queue mutation, and no new selection authority. Do not merge this
//! command until the transport and full Studio lifecycle are qualified.
use super::*;
use std::os::windows::io::AsHandle;
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc};
use std::time::Instant;

const MAX_REQUESTS: usize = 16;
const MAX_REPLY: usize = 40 * 1024;
const IDLE: Duration = Duration::from_secs(2);
const TRIP: Duration = Duration::from_secs(8);
const LIFETIME: Duration = Duration::from_secs(45);

fn receive(input: &mut impl Read, admitting: &AtomicBool) -> io::Result<Option<Vec<u8>>> {
    let mut header = [0; 4];
    match input.read_exact(&mut header[..1]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        other => other?,
    }
    if !admitting.swap(false, Ordering::AcqRel) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Overlapping previews"));
    }
    input.read_exact(&mut header[1..])?;
    let n = u32::from_le_bytes(header) as usize;
    if n == 0 || n > super::super::REQUEST_LIMIT {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Preview frame outside limit"));
    }
    let mut body = vec![0; n];
    input.read_exact(&mut body)?;
    // Existing read_input reads only one JSON line; disallow additional lines
    // or trailing bytes inside a frame before dispatching that same parser.
    if body.last() != Some(&b'\n') || body[..n-1].contains(&b'\n') {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Expected one request line"));
    }
    Ok(Some(body))
}

pub(super) fn run() -> crate::Result<()> {
    let started = Instant::now();
    let hard_end = started + LIFETIME;
    let mut input = BufReader::new(File::from(io::stdin().as_handle().try_clone_to_owned()?));
    let mut output = File::from(io::stdout().as_handle().try_clone_to_owned()?);
    let admitting = Arc::new(AtomicBool::new(true));
    let connected = Arc::new(AtomicBool::new(true));
    let gate = admitting.clone();
    let open = connected.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new().name("preview-burst-input".into()).spawn(move || {
        loop {
            match receive(&mut input, &gate) {
                Ok(Some(body)) => { if tx.try_send(body).is_err() { break; } },
                _ => break,
            }
        }
        open.store(false, Ordering::Release);
    })?;
    // A stalled decoder or pipe must not keep this experimental child alive
    // indefinitely. A hard lifetime is measured from process admission.
    let (budget, deadlines) = mpsc::channel::<Instant>();
    std::thread::Builder::new().name("preview-burst-cap".into()).spawn(move || {
        let mut next = started + IDLE + Duration::from_secs(1);
        loop {
            let bound = hard_end.min(next);
            let remaining = bound.saturating_duration_since(Instant::now());
            if remaining.is_zero() { std::process::exit(124); }
            match deadlines.recv_timeout(remaining) {
                Ok(t) => {
                    if Instant::now() >= bound { std::process::exit(124); }
                    next = t;
                },
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => std::process::exit(124),
            }
        }
    })?;
    for n in 0..MAX_REQUESTS {
        let body = match rx.recv_timeout(IDLE) {
            Ok(body) => body,
            Err(_) => break,
        };
        if !connected.load(Ordering::Acquire) || Instant::now() >= hard_end { break; }
        let deadline = hard_end.min(Instant::now() + TRIP);
        budget.send(deadline)?;
        let response = read_input::<MediaSelection>(io::Cursor::new(body), "Invalid preview request.")
            .and_then(media_thumbnail).unwrap_or_else(failed);
        let wire = serde_json::to_vec(&response)?;
        if wire.is_empty() || wire.len() > MAX_REPLY || !connected.load(Ordering::Acquire) || Instant::now() >= deadline {
            break;
        }
        output.write_all(&(wire.len() as u32).to_le_bytes())?;
        // Admits at most one next frame after the terminal header starts.
        admitting.store(n + 1 < MAX_REQUESTS, Ordering::Release);
        output.write_all(&wire)?;
        output.flush()?;
        budget.send(Instant::now() + IDLE + Duration::from_secs(1))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(body: &[u8]) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
        bytes.extend(body);
        bytes
    }
    #[test]
    fn transport_bounds_and_overlap() {
        let gate = AtomicBool::new(true);
        let body = b"{}\n";
        assert_eq!(receive(&mut io::Cursor::new(frame(body)), &gate).unwrap().unwrap(), body);
        assert!(receive(&mut io::Cursor::new(frame(body)), &gate).is_err());
        for wire in [frame(b""), frame(b"{}\n{}\n"), frame(b"{}"), vec![3,0],
                     vec![3,0,0,0,b'{'], (8193u32).to_le_bytes().to_vec()] {
            gate.store(true, Ordering::Release);
            assert!(receive(&mut io::Cursor::new(wire), &gate).is_err());
        }
        assert!(receive(&mut io::Cursor::new(Vec::<u8>::new()), &gate).unwrap().is_none());
    }
}
