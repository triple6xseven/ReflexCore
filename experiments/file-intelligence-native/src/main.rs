//! Experimental independent reader for owned File Intelligence snapshots.
mod changes;
mod content;
#[path = "../../../src/file_intelligence/content_witness.rs"]
mod content_witness;
#[path = "../../../src/file_intelligence/keywords.rs"]
mod keywords;
mod freshness;
#[path = "../../../src/file_intelligence/framed_session.rs"]
mod framed_session;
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
use std::time::Instant;

fn serve(open: impl FnOnce() -> Result<store::Snapshot>) -> Result<()> {
    let started = Instant::now();
    let snapshot = open()?;
    eprintln!(
        "Snapshot opened in {:.3} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    framed_session::run(framed_session::Oversize::Retire, |input, cancel, deadline, publish| {
        let query = serde_json::from_slice::<search_contract::SearchPreview>(input)?;
        search::run(&snapshot, query, cancel, deadline, publish)
    })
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
    framed_session::write_final(&mut io::stdout().lock(), &reply)?;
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
            let request = framed_session::receive(&mut input(), None)?.ok_or("Expected one content request")?;
            let query = serde_json::from_slice(&request)?;
            let snapshot = store::Snapshot::open(Path::new(file), false)?;
            let reply = content::run(&snapshot, query)?;
            framed_session::write_final(&mut io::stdout().lock(), &reply)?;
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
