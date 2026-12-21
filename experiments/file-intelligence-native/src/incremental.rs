//! Bounded refresh of unchanged directory membership using live watch hints.
use crate::{
    local_files,
    notifications::Change,
    source,
    store::{self, InputDirectory, InputRow, Row, Snapshot},
    windows_scan as windows,
};
use ::windows::Win32::Storage::FileSystem::FILE_ACTION_MODIFIED;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const MAX_EVENTS: usize = 256;
const MAX_PARENTS: usize = 16;
const MAX_DIRECT_ENTRIES: usize = 4_096;

pub(crate) struct Rows {
    pub(crate) directories: Vec<InputDirectory>,
    pub(crate) rows: Vec<InputRow>,
    pub(crate) files: i64,
    pub(crate) logical_bytes: i64,
    pub(crate) scanned_files: usize,
    pub(crate) scanned_directories: usize,
}

#[derive(Default)]
struct Parent<'a> {
    events: BTreeSet<&'a str>,
    children: BTreeMap<&'a str, (usize, Row<'a>)>,
    identity: Option<[u8; 16]>,
}

fn ordinary_name(name: &str) -> bool {
    local_files::index_name(name) && !windows::excluded(name)
}

fn copy_row(row: Row<'_>, key: &str) -> InputRow {
    InputRow(
        row.id,
        row.parent,
        row.name.into(),
        key.into(),
        row.extension.into(),
        row.is_directory,
        row.size,
        row.created,
        row.modified,
        row.attributes,
        row.file_id.map(str::to_owned),
        // A watch on this scope cannot certify link counts outside it.
        false,
    )
}

fn same_metadata(before: Row<'_>, after: &windows::Observation) -> bool {
    before.size == after.size
        && before.created == after.created
        && before.modified == after.modified
        && before.attributes == after.attributes
}

/// A missing result requires a full scan. The caller must bind the change
/// list to the predecessor through a continuous watcher and check for more
/// events at publication.
pub(crate) fn collect(
    root: &Path,
    previous: &Snapshot,
    changes: &[Change],
    volume: u64,
    stopped: &AtomicBool,
) -> Option<Rows> {
    if previous.complete_coverage() != Some(true)
        || Path::new(previous.root()) != root
        || u64::from_str_radix(previous.volume()?, 16).ok()? != volume
        || changes.is_empty()
        || changes.len() > MAX_EVENTS
    {
        return None;
    }
    source::content_root(root).ok()?;

    let directory_count = u32::try_from(previous.directory_count()).ok()?;
    let directories: BTreeMap<_, _> = (0..directory_count)
        .map(|id| (previous.directory_relative(id), id))
        .collect();
    if directories.len() != directory_count as usize || directories.get("") != Some(&0) {
        return None;
    }

    let mut parents: BTreeMap<u32, Parent<'_>> = BTreeMap::new();
    for change in changes {
        if change.action != FILE_ACTION_MODIFIED.0 {
            return None;
        }
        let path = change.path.to_str()?;
        if !path.split('\\').all(ordinary_name) {
            return None;
        }
        let (parent, name) = path.rsplit_once('\\').unwrap_or(("", path));
        let id = *directories.get(parent)?;
        parents.entry(id).or_default().events.insert(name);
        if parents.len() > MAX_PARENTS {
            return None;
        }
    }
    if let Some(parent) = parents.get_mut(&0) {
        parent.identity = previous.root_file_id();
    }

    let mut selected_ids = BTreeMap::new();
    let mut direct_entries = 0;
    for index in 0..previous.len() {
        if stopped.load(Ordering::Acquire) {
            return None;
        }
        let row = previous.row(index);
        if row.is_directory {
            let path = Path::new(previous.directory_relative(row.parent)).join(row.name);
            if let Some(parent) = directories
                .get(path.to_str()?)
                .and_then(|id| parents.get_mut(id))
            {
                if parent.identity.is_some() {
                    return None;
                }
                parent.identity = Some(store::parse_file_id(row.file_id?).ok()?);
            }
        }
        if let Some(parent) = parents.get_mut(&row.parent) {
            if !ordinary_name(row.name)
                || parent.children.insert(row.name, (index, row)).is_some()
                || !row.is_directory
                    && (!row.single_link || selected_ids.insert(row.file_id?, index).is_some())
            {
                return None;
            }
            direct_entries += 1;
            if direct_entries > MAX_DIRECT_ENTRIES {
                return None;
            }
        }
    }

    let mut refreshed = BTreeMap::new();
    let mut scanned_files = 0;
    let scanned_directories = parents.len();
    for (id, mut parent) in parents {
        if !parent.events.iter().all(|name| {
            parent
                .children
                .get(name)
                .is_some_and(|(_, row)| !row.is_directory)
        }) {
            return None;
        }
        let path = root.join(previous.directory_relative(id));
        let pinned = windows::scope(&path).ok()?;
        let handle = pinned.index_handle().ok()?;
        if windows::canonical_scope(&pinned).ok()? != path
            || source::identity(handle).ok()? != (volume, parent.identity?)
        {
            return None;
        }
        let mut reader = windows::Entries::new(handle.try_clone().ok()?);
        while let Some(child) = reader.next(&path).ok()? {
            if stopped.load(Ordering::Acquire) {
                return None;
            }
            let windows::Child::Entry(observed) = child else {
                return None;
            };
            let (index, before) = parent.children.remove(observed.name.as_str())?;
            if before.is_directory != observed.directory
                || before.file_id != observed.identity.as_deref()
                || (!parent.events.contains(observed.name.as_str())
                    && !same_metadata(before, &observed))
            {
                return None;
            }
            if observed.directory {
                continue;
            }
            let identity = store::parse_file_id(before.file_id?).ok()?;
            if observed.size.is_none()
                || !source::single_link(reader.handle(), &observed.name, (volume, identity)).ok()?
            {
                return None;
            }
            let mut row = copy_row(before, previous.key(index));
            row.6 = observed.size;
            row.7 = observed.created;
            row.8 = observed.modified;
            row.9 = observed.attributes;
            row.11 = true;
            refreshed.insert(index, row);
            scanned_files += 1;
        }
        if !parent.children.is_empty() {
            return None;
        }
    }

    let mut files = 0;
    let mut logical_bytes = 0_i64;
    let mut rows = Vec::with_capacity(previous.len());
    for index in 0..previous.len() {
        if stopped.load(Ordering::Acquire) {
            return None;
        }
        let prior = previous.row(index);
        if prior
            .file_id
            .and_then(|identity| selected_ids.get(identity))
            .is_some_and(|witness| *witness != index)
        {
            return None;
        }
        let row = refreshed
            .remove(&index)
            .unwrap_or_else(|| copy_row(prior, previous.key(index)));
        if !row.5 {
            files += 1;
            logical_bytes = logical_bytes.checked_add(row.6?)?;
        }
        rows.push(row);
    }
    Some(Rows {
        directories: (0..directory_count)
            .map(|id| InputDirectory {
                relative: previous.directory_relative(id).into(),
                key: previous.directory_key(id).into(),
            })
            .collect(),
        rows,
        files,
        logical_bytes,
        scanned_files,
        scanned_directories,
    })
}
