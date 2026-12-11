use crate::{
    local_files, scan_walk, source,
    store::{
        self, BuildPhase, Coverage, InputDirectory, InputHeader, InputRootBinding, InputRow,
        Snapshot,
    },
    windows_scan as windows, Result,
};
use serde::Serialize;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

const MAX_OBSERVATIONS: usize = 100_000;
const MAX_STRING_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
struct ScanRows {
    directories: Vec<InputDirectory>,
    rows: Vec<InputRow>,
    string_bytes: usize,
    link_root: Option<(PathBuf, u64)>,
}

impl ScanRows {
    fn admit(&mut self, bytes: usize) -> Result<()> {
        self.string_bytes += bytes;
        if self.rows.len() + self.directories.len() >= MAX_OBSERVATIONS
            || self.string_bytes > MAX_STRING_BYTES
        {
            return Err("Direct scan exceeds the experimental collection budget".into());
        }
        Ok(())
    }
}

impl scan_walk::Sink for ScanRows {
    type DirectoryId = u32;

    fn directory(&mut self, relative: &str, key: String) -> Result<u32> {
        self.admit(relative.len() + key.len())?;
        let id = self.directories.len() as u32;
        self.directories.push(InputDirectory {
            relative: relative.into(),
            key,
        });
        Ok(id)
    }

    fn entry(&mut self, parent: u32, entry: windows::Observation) -> Result<()> {
        let key = windows::fold(&entry.name);
        let extension = scan_walk::extension(&entry.name, entry.directory);
        self.admit(
            entry.name.len()
                + key.len()
                + extension.len()
                + entry.identity.as_ref().map_or(0, String::len),
        )?;
        let single_link = !entry.directory
            && self.link_root.as_ref().is_some_and(|(root, volume)| {
                entry
                    .identity
                    .as_deref()
                    .and_then(|id| store::parse_file_id(id).ok())
                    .is_some_and(|id| {
                        source::single_link(
                            root,
                            &self.directories[parent as usize].relative,
                            &entry.name,
                            (*volume, id),
                        )
                        .unwrap_or(false)
                    })
            });
        let id = self.rows.len() as i64 + 1;
        self.rows.push(InputRow(
            id,
            parent,
            entry.name,
            key,
            extension,
            entry.directory,
            entry.size,
            entry.created,
            entry.modified,
            entry.attributes,
            entry.identity,
            single_link,
        ));
        Ok(())
    }

    fn totals(&mut self, _directory: u32, _totals: &scan_walk::Totals) -> Result<()> {
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    scope: i64,
    generation: i64,
    root: String,
    observed_utc_ms: i64,
    coverage: &'static str,
    rows: usize,
    files: i64,
    dirs: i64,
    skipped: i64,
    logical_bytes: i64,
}

fn check_stop(stopped: &AtomicBool) -> io::Result<()> {
    if stopped.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Direct scan cancelled",
        ));
    }
    Ok(())
}

pub(crate) fn disjoint(root: &Path, storage: &Path) -> Result<()> {
    if storage
        .ancestors()
        .any(|path| path.as_os_str().eq_ignore_ascii_case(root.as_os_str()))
        || root
            .ancestors()
            .any(|path| path.as_os_str().eq_ignore_ascii_case(storage.as_os_str()))
    {
        return Err("Source and destination directories must be disjoint".into());
    }
    Ok(())
}

pub(crate) fn fresh_token() -> io::Result<[u8; 16]> {
    let mut token = [0; 16];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            token.as_mut_ptr(),
            token.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 || token == [0; 16] {
        return Err(io::Error::other("Could not generate an FIDX owner token"));
    }
    Ok(token)
}

pub(crate) fn run(
    root: &Path,
    previous_path: Option<&Path>,
    output: &Path,
    scope: i64,
    generation: i64,
) -> Result<Receipt> {
    let source = windows::scope(root)?;
    let previous = previous_path
        .map(|path| Snapshot::open(path, true))
        .transpose()?;
    collect(
        source,
        previous,
        output,
        scope,
        generation,
        None,
        false,
        || Ok(()),
    )
}

pub(crate) fn collect(
    source: local_files::Directory,
    previous: Option<Snapshot>,
    output: &Path,
    scope: i64,
    generation: i64,
    managed_token: Option<[u8; 16]>,
    link_witnesses: bool,
    before_publish: impl FnOnce() -> Result<()>,
) -> Result<Receipt> {
    if scope <= 0 || generation <= 0 || (previous.is_none() && generation != 1) {
        return Err("Invalid direct scan scope or generation".into());
    }
    let mut root = windows::canonical_scope(&source)?;
    let root_label = root.to_str().ok_or("Unsupported source path")?.to_owned();
    let handle = source.index_handle()?;
    let (volume, file_id) = windows::physical_file_id(local_files::object_identity(handle)?);
    let output_parent = output
        .parent()
        .ok_or("Expected an absolute snapshot path")?;
    let storage = windows::scope(output_parent)?;
    let storage_path = windows::canonical_scope(&storage)?;
    disjoint(&root, &storage_path)?;
    let output = storage_path.join(output.file_name().ok_or("Expected a snapshot filename")?);
    let root_id = store::parse_file_id(&file_id)?;
    if let Some(prior) = &previous {
        if prior.scope() != scope
            || prior.generation().checked_add(1) != Some(generation)
            || prior.root() != root_label
            || prior.volume() != Some(volume.as_str())
            || prior.root_file_id() != Some(root_id)
            || prior.managed_token() != managed_token
        {
            return Err(
                "Refresh does not match the previous scope, root or next generation".into(),
            );
        }
    }

    let mut permission = [0; 17];
    permission[0] = b'P';
    permission[1..].copy_from_slice(&fresh_token()?);
    let challenge = permission[1..]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let stopped = Arc::new(AtomicBool::new(false));
    let closed = stopped.clone();
    let (owner, permit) = mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let mut response = [0; 17];
        if io::stdin().read_exact(&mut response).is_ok() && response == permission {
            let _ = owner.send(());
        } else {
            closed.store(true, Ordering::Release);
        }
    })?;

    let mut observed = ScanRows::default();
    if link_witnesses {
        source::content_root(&root)?;
        observed.link_root = Some((
            root.clone(),
            local_files::object_identity(handle)?.parts().0,
        ));
    }
    let result = scan_walk::run(
        &mut root,
        handle.try_clone()?,
        &storage_path,
        &stopped,
        &mut observed,
    )?;
    let observed_utc_ms = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    check_stop(&stopped)?;
    observed
        .rows
        .sort_unstable_by(|a, b| (&a.3, a.0).cmp(&(&b.3, b.0)));
    let rows = observed.rows.len();
    let coverage = if result.skipped == 0 {
        Coverage::Complete
    } else {
        Coverage::Partial
    };
    let receipt = Receipt {
        scope,
        generation,
        root: root_label.clone(),
        observed_utc_ms,
        coverage: if coverage == Coverage::Complete {
            "complete"
        } else {
            "partial"
        },
        rows,
        files: result.totals.files,
        dirs: result.dirs,
        skipped: result.skipped,
        logical_bytes: result.totals.logical,
    };
    let manifest = InputHeader {
        scope,
        generation,
        root: root_label.clone(),
        volume: Some(volume),
        root_binding: Some(InputRootBinding { file_id, coverage }),
        observed_utc_ms: Some(observed_utc_ms),
        managed_token,
        link_witnesses,
        directories: observed.directories,
        rows,
    };
    let mut before_publish = Some(before_publish);
    store::write_snapshot(
        &output,
        manifest,
        observed
            .rows
            .into_iter()
            .map(|row| check_stop(&stopped).map(|()| row)),
        None,
        previous.as_ref(),
        |phase| {
            check_stop(&stopped)?;
            if phase == BuildPhase::Publish {
                eprintln!(
                    "{phase}",
                    phase = serde_json::json!({"phase":"ready_to_publish","challenge":challenge})
                );
                permit.recv_timeout(Duration::from_secs(15)).map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::Interrupted,
                        "Direct scan publication not authorized",
                    )
                })?;
                if let Some(commit) = before_publish.take() {
                    commit().map_err(|error| io::Error::other(error.to_string()))?;
                }
            }
            Ok(())
        },
    )?;
    Ok(receipt)
}
