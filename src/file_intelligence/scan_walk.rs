//! Shared read-only traversal for snapshot stores.
use super::windows;
use crate::{local_files, Result};
use serde_json::json;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(super) const MAX_ENTRIES: i64 = 1_000_000;
// Bound traversal inputs independently of the number of retained entries.
// Excluded/unreadable records must not hold the snapshot writer indefinitely.
const MAX_OBSERVATIONS: usize = 1_000_000;
pub(super) const MAX_DEPTH: usize = 96;

/// Receive the traversal's directory keys, row observations and subtree totals
/// in walk order. A full walk lends the current enumeration handle for the
/// duration of an entry callback. Targeted reconciliations can pass no handle.
/// The sink owns staging and decides when to publish.
pub(super) trait Sink {
    type DirectoryId: Copy;

    fn directory(&mut self, relative: &str, key: String) -> Result<Self::DirectoryId>;
    fn entry(
        &mut self,
        parent: Self::DirectoryId,
        entry: windows::Observation,
        directory: Option<&File>,
    ) -> Result<()>;
    fn totals(&mut self, id: Self::DirectoryId, totals: &Totals) -> Result<()>;
}

pub(super) struct ScanSummary {
    pub totals: Totals,
    pub dirs: i64,
    pub skipped: i64,
}

pub(super) fn run<S: Sink>(
    root: &mut PathBuf,
    handle: File,
    excluded_store: &Path,
    cancel: &AtomicBool,
    sink: &mut S,
) -> Result<ScanSummary> {
    run_with_budget(root, handle, excluded_store, cancel, sink, MAX_OBSERVATIONS)
}

pub(super) fn run_with_budget<S: Sink>(
    root: &mut PathBuf,
    handle: File,
    excluded_store: &Path,
    cancel: &AtomicBool,
    sink: &mut S,
    limit: usize,
) -> Result<ScanSummary> {
    let mut work = ScanWork::new(sink, excluded_store, cancel);
    // Only the full-snapshot entry point sets this budget. Targeted
    // reconciliation retains its existing independent limits.
    work.remaining_observations = Some(limit);
    work.report();
    let totals = work.scan_directory(root, &mut String::new(), handle, 0)?;
    work.check()?;
    work.report();
    Ok(ScanSummary {
        totals,
        dirs: work.dirs,
        skipped: work.skipped,
    })
}

pub(super) fn extension(name: &str, directory: bool) -> String {
    if directory {
        return String::new();
    }
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .map_or_else(String::new, windows::fold)
}

#[derive(Default)]
pub(super) struct Totals {
    pub files: i64,
    pub logical: i64,
}

impl Totals {
    pub(super) fn add(&mut self, more: Totals) -> Result<()> {
        self.files += more.files;
        self.logical = self
            .logical
            .checked_add(more.logical)
            .ok_or("Indexed logical total overflow")?;
        Ok(())
    }
}

pub(super) struct ScanWork<'a, S: Sink> {
    pub sink: &'a mut S,
    pub dirs: i64,
    pub files: i64,
    pub skipped: i64,
    remaining_observations: Option<usize>,
    observation_truncated: bool,
    started: Instant,
    progress: Instant,
    cancel: &'a AtomicBool,
    pub store: &'a Path,
}

impl<'a, S: Sink> ScanWork<'a, S> {
    pub(super) fn new(sink: &'a mut S, store: &'a Path, cancel: &'a AtomicBool) -> Self {
        let started = Instant::now();
        Self {
            sink,
            dirs: 0,
            files: 0,
            skipped: 0,
            remaining_observations: None,
            observation_truncated: false,
            started,
            progress: started,
            cancel,
            store,
        }
    }

    pub(super) fn insert(
        &mut self,
        parent: S::DirectoryId,
        entry: windows::Observation,
        directory: Option<&File>,
    ) -> Result<()> {
        self.sink.entry(parent, entry, directory)
    }

    fn check(&mut self) -> Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            return Err("File indexing cancelled".into());
        }
        if self.progress.elapsed() >= Duration::from_millis(180) {
            self.report();
        }
        Ok(())
    }

    fn report(&mut self) {
        eprintln!(
            "{}",
            json!({
                "phase":"enumerating","files":self.files,"dirs":self.dirs,
                "skipped":self.skipped,"elapsed_ms":self.started.elapsed().as_millis()
            })
        );
        self.progress = Instant::now();
    }

    pub(super) fn scan_directory(
        &mut self,
        path: &mut PathBuf,
        relative: &mut String,
        handle: File,
        depth: usize,
    ) -> Result<Totals> {
        self.check()?;
        let location = windows::fold(path.to_str().ok_or("Unsupported directory name")?);
        let id = self.sink.directory(relative, location)?;
        self.dirs += 1;
        let mut reader = windows::Entries::new(handle);
        let mut totals = Totals::default();
        loop {
            self.check()?;
            if self.observation_truncated {
                break;
            }
            let observed = match reader.next(path) {
                Ok(Some(observed)) => observed,
                Ok(None) => break,
                Err(_) => {
                    self.skipped += 1;
                    break;
                }
            };
            if let Some(remaining) = self.remaining_observations.as_mut() {
                if *remaining == 0 {
                    // We saw a real extra record, not EOF. Count it once
                    // and unwind the entire recursion without taking more
                    // observations from any ancestor.
                    self.observation_truncated = true;
                    self.skipped += 1;
                    break;
                }
                *remaining -= 1;
            }
            if self.dirs + self.files >= MAX_ENTRIES {
                self.skipped += 1;
                break;
            }
            let windows::Child::Entry(observed) = observed else {
                self.skipped += 1;
                continue;
            };
            let sub = if observed.directory {
                path.push(&observed.name);
                let old = relative.len();
                if old > 0 {
                    relative.push('\\');
                }
                relative.push_str(&observed.name);
                let protected = path
                    .as_os_str()
                    .eq_ignore_ascii_case(self.store.as_os_str());
                let sub = if protected || depth == MAX_DEPTH {
                    None
                } else {
                    windows::open_directory(path).ok().filter(|pin| {
                        observed.identity.as_ref().is_none_or(|expected| {
                            local_files::object_identity(pin)
                                .ok()
                                .is_some_and(|identity| {
                                    &windows::physical_file_id(identity).1 == expected
                                })
                        })
                    })
                };
                let result = if let Some(sub) = sub {
                    Some(self.scan_directory(path, relative, sub, depth + 1)?)
                } else {
                    self.skipped += 1;
                    None
                };
                path.pop();
                relative.truncate(old);
                result
            } else {
                self.files += 1;
                if observed.size.is_none() {
                    self.skipped += 1;
                }
                Some(Totals {
                    files: 1,
                    logical: observed.size.unwrap_or(0),
                })
            };
            if let Some(sub) = sub {
                self.insert(id, observed, Some(reader.handle()))?;
                totals.add(sub)?;
            }
        }
        self.sink.totals(id, &totals)?;
        Ok(totals)
    }
}

#[cfg(test)]
#[path = "scan_walk/budget_tests.rs"]
mod budget_tests;
