//! Experimental independent reader for owned File Intelligence snapshots.
mod changes;
mod content;
#[path = "../../../src/file_intelligence/content_witness.rs"]
mod content_witness;
#[path = "../../../src/file_intelligence/keywords.rs"]
mod keywords;
mod freshness;
mod incremental;
#[allow(dead_code)]
#[path = "../../../src/local_files.rs"]
mod local_files;
mod monitor;
#[path = "../../../src/file_intelligence/name_key.rs"]
mod name_key;
#[path = "../../../src/file_intelligence/notifications.rs"]
mod notifications;
mod scan;
#[path = "../../../src/file_intelligence/scan_walk.rs"]
mod scan_walk;
mod scope;
#[allow(dead_code)]
#[path = "../../../src/file_intelligence/windows.rs"]
mod windows_scan;
use windows_scan as windows;

type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
mod mapping;
mod pair;
mod parent_filter;
mod publication;
#[path = "../../../src/file_intelligence/search_contract.rs"]
mod search_contract;
mod search;
mod source;
mod stage_slot;
mod tail_window;
mod store;

use std::io::{self, BufReader, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const REQUEST_LIMIT: usize = 64 * 1024;
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const ERROR_LIMIT: usize = 1024;
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

fn receive(input: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0; 4];
    match input.read_exact(&mut length[..1]) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        result => result?,
    }
    input.read_exact(&mut length[1..])?;
    let size = u32::from_le_bytes(length) as usize;
    if size == 0 || size > REQUEST_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid request length",
        ));
    }
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

fn frame(output: &mut impl Write, kind: u8, body: &[u8]) -> io::Result<()> {
    if body.is_empty() || body.len() > RESPONSE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid response length",
        ));
    }
    let mut header = [kind; 5];
    header[1..].copy_from_slice(&(body.len() as u32).to_le_bytes());
    output.write_all(&header)?;
    output.write_all(body)?;
    output.flush()
}

fn serve(open: impl FnOnce() -> Result<store::Snapshot>) -> Result<()> {
    let started = Instant::now();
    let snapshot = open()?;
    eprintln!(
        "Snapshot opened in {:.3} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    // Allow an idle test-owned worker to retire even while stdin is open.
    // The benchmark owner owns process termination if an output pipe stalls.
    let (send, received) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let mut input = BufReader::new(io::stdin().lock());
        loop {
            let item = receive(&mut input);
            let stop = !matches!(item, Ok(Some(_)));
            if send.send(item).is_err() || stop {
                return;
            }
        }
    })?;
    let mut output = io::stdout().lock();
    while let Ok(item) = received.recv_timeout(IDLE_TIMEOUT) {
        let Some(request) = item? else {
            return Ok(());
        };
        let mut delivery = Ok(());
        let reply = serde_json::from_slice::<search_contract::SearchPreview>(&request)
            .map_err(Box::<dyn std::error::Error>::from)
            .and_then(|query| {
                search::run(&snapshot, query, |page| {
                    delivery = frame(&mut output, b'P', &serde_json::to_vec(page)?);
                    if delivery.is_err() {
                        return Err(io::Error::new(
                            io::ErrorKind::BrokenPipe,
                            "Page output failed",
                        ));
                    }
                    Ok(())
                })
            });
        // A partial frame cannot be followed by an error frame.
        delivery?;
        match reply {
            Ok(final_page) => frame(&mut output, b'F', &serde_json::to_vec(&final_page)?)?,
            Err(error) => {
                let message = error.to_string();
                let end = message.floor_char_boundary(ERROR_LIMIT.min(message.len()));
                frame(&mut output, b'E', &message.as_bytes()[..end])?;
            }
        }
    }
    Ok(())
}

fn describe_pair(
    current: &Path,
    previous: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Drop the pages faulted by full validation before validating the other
    // file. The underlying read-only handles stay pinned through delivery.
    let current = store::Snapshot::open(current, true)?;
    let previous = match previous.map(|path| store::Snapshot::open(path, true)) {
        Some(Ok(snapshot)) => Some(snapshot),
        Some(Err(error)) if error.kind() == io::ErrorKind::NotFound => None,
        Some(Err(error)) => return Err(error.into()),
        None => None,
    };
    let reply = pair::describe(&current, previous.as_ref());
    frame(&mut io::stdout().lock(), b'F', &serde_json::to_vec(&reply)?)?;
    Ok(())
}

fn reply(value: impl serde::Serialize) -> Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, &value)?;
    output.write_all(b"\n")?;
    Ok(())
}

fn run() -> Result<()> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [mode, root, directory, scope_id] if mode == "scope-init" => {
            reply(scope::init(Path::new(root), Path::new(directory), positive(scope_id)?)?)?;
        }
        [mode, directory, scope_id] if mode == "active" => {
            reply(scope::active(Path::new(directory), positive(scope_id)?)?)?;
        }
        [mode, root, directory, scope_id, generation] if mode == "advance" => {
            reply(scope::advance(Path::new(root), Path::new(directory), positive(scope_id)?, nonnegative(generation)?)?)?;
        }
        [mode, root, directory, scope_id, generation] if mode == "advance-changes" => {
            reply(scope::advance_changes(
                Path::new(root), Path::new(directory), positive(scope_id)?, nonnegative(generation)?,
            )?)?;
        }
        [mode, directory, scope_id, generation, offset, limit] if mode == "changes" => {
            use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
            let scope_id = positive(scope_id)?;
            let generation = positive(generation)?;
            let offset = usize::try_from(nonnegative(offset)?)?;
            let limit = usize::try_from(positive(limit)?)?;
            if limit > changes::MAX_PAGE {
                return Err("Snapshot comparison pagination exceeds its bounds".into());
            }
            let cancelled = Arc::new(AtomicBool::new(false));
            let closed = Arc::clone(&cancelled);
            std::thread::Builder::new().spawn(move || {
                let _ = io::stdin().read(&mut [0]);
                closed.store(true, Ordering::Release);
            })?;
            scope::changes(Path::new(directory), scope_id, generation, offset, limit, &cancelled)?;
        }
        [mode, root, directory, scope_id, generation] if mode == "watch-check" => {
            reply(scope::watch_check(
                Path::new(root), Path::new(directory), positive(scope_id)?, positive(generation)?,
            )?)?;
        }
        [mode, root, directory, scope_id, generation] if mode == "resume" => {
            reply(scope::resume(
                Path::new(root), Path::new(directory), positive(scope_id)?, positive(generation)?,
            )?)?;
        }
        [mode, root, directory, scope_id] if mode == "monitor-status" => {
            reply(scope::monitor_status(Path::new(root), Path::new(directory), positive(scope_id)?)?)?;
        }
        [mode, root, directory, scope_id, revision] if mode == "monitor-pause" || mode == "monitor-stop" => {
            let requested = if mode == "monitor-pause" { monitor::Mode::Paused } else { monitor::Mode::Stopped };
            reply(scope::monitor_control(
                Path::new(root), Path::new(directory), positive(scope_id)?, nonnegative(revision)? as u64, requested,
            )?)?;
        }
        [mode, root, directory, scope_id, generation, revision, request] if mode == "monitor-run" => {
            let (start, incremental) = match request.to_str() {
                Some("start") => (true, false),
                Some("resume") => (false, false),
                Some("start-incremental") => (true, true),
                Some("resume-incremental") => (false, true),
                _ => return Err("Expected start, resume, start-incremental or resume-incremental".into()),
            };
            scope::monitor_run(
                Path::new(root), Path::new(directory), positive(scope_id)?, positive(generation)?, nonnegative(revision)? as u64, start, incremental,
            )?;
        }
        [mode, directory, scope_id, generation] if mode == "retain" => {
            reply(scope::retain(Path::new(directory), positive(scope_id)?, nonnegative(generation)?)?)?;
        }
        [mode, root, file, scope, generation] if mode == "scan" => {
            reply(scan::run(Path::new(root), None, Path::new(file), positive(scope)?, positive(generation)?)?)?;
        }
        [mode, root, previous, file, scope, generation] if mode == "refresh-scan" => {
            reply(scan::run(Path::new(root), Some(Path::new(previous)), Path::new(file), positive(scope)?, positive(generation)?)?)?;
        }
        [mode, file, options @ ..] if mode == "build" => {
            store::build(Path::new(file), input(), max_bytes(options)?)?;
        }
        [mode, previous, file, options @ ..] if mode == "refresh" => {
            store::refresh(Path::new(previous), Path::new(file), input(), max_bytes(options)?)?;
        }
        [mode, current] if mode == "pair" => describe_pair(Path::new(current), None)?,
        [mode, previous, current] if mode == "pair" => {
            describe_pair(Path::new(current), Some(Path::new(previous)))?;
        }
        [mode, file] if mode == "content" => {
            let request = receive(&mut input())?.ok_or("Expected one content request")?;
            let query = serde_json::from_slice(&request)?;
            let snapshot = store::Snapshot::open(Path::new(file), false)?;
            let reply = content::run(&snapshot, query)?;
            frame(&mut io::stdout().lock(), b'F', &serde_json::to_vec(&reply)?)?;
        }
        [mode, file] if mode == "serve" || mode == "serve-remap" => {
            serve(|| Ok(store::Snapshot::open(Path::new(file), mode == "serve-remap")?))?;
        }
        [mode, directory, scope_id, generation] if mode == "serve-pinned" => {
            serve(|| scope::pinned(Path::new(directory), positive(scope_id)?, positive(generation)?))?;
        }
        _ => {
            return Err(
                "Usage: reflex-file-index-native <build|serve|serve-remap|content> <snapshot> | refresh <previous> <snapshot> | pair [<previous>] <current> | scan <root> <snapshot> <scope> <generation> | refresh-scan <root> <previous> <snapshot> <scope> <generation> | scope-init <root> <directory> <scope> | advance <root> <directory> <scope> <expected-generation> | active <directory> <scope> | serve-pinned <directory> <scope> <generation> | advance-changes <root> <directory> <scope> <expected-generation> | changes <directory> <scope> <generation> <offset> <limit> | watch-check <root> <directory> <scope> <expected-generation> | resume <root> <directory> <scope> <expected-generation> | monitor-status <root> <directory> <scope> | monitor-pause|monitor-stop <root> <directory> <scope> <revision> | monitor-run <root> <directory> <scope> <generation> <revision> <start|resume|start-incremental|resume-incremental> | retain <directory> <scope> <expected-generation>".into(),
            )
        }
    }
    Ok(())
}

fn positive(value: &std::ffi::OsStr) -> Result<i64> {
    let value = value
        .to_str()
        .ok_or("Expected a positive scope or generation")?
        .parse::<i64>()?;
    if value <= 0 {
        return Err("Expected a positive scope or generation".into());
    }
    Ok(value)
}

fn nonnegative(value: &std::ffi::OsStr) -> Result<i64> {
    let value = value
        .to_str()
        .ok_or("Expected a nonnegative generation")?
        .parse::<i64>()?;
    if value < 0 {
        return Err("Expected a nonnegative generation".into());
    }
    Ok(value)
}

fn input() -> BufReader<io::StdinLock<'static>> {
    BufReader::new(io::stdin().lock())
}

fn max_bytes(options: &[std::ffi::OsString]) -> Result<Option<u64>, Box<dyn std::error::Error>> {
    Ok(match options {
        [] => None,
        [flag, bytes] if flag == "--max-snapshot-bytes" => Some(
            bytes
                .to_str()
                .ok_or("Invalid snapshot byte limit")?
                .parse::<u64>()?,
        ),
        _ => return Err("Expected optional --max-snapshot-bytes <bytes>".into()),
    })
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
