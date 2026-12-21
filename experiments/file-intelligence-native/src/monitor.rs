use crate::{publication::Destination, windows_scan as fs_scan, Result};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::{
    Foundation::{HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_OPEN_REPARSE_POINT,
};

const LOG: &str = ".fidx-monitor.log";
const MAX_LOG_BYTES: u64 = 128 * 1024;
const MAX_RECORD_BYTES: u64 = 512;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Stopped,
    Paused,
    Enabled,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Reason {
    Operator,
    Reconciling,
    Watching,
    Events,
    NotificationGap,
    WatchExpired,
    SourceChanged,
    GenerationChanged,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Control {
    version: u8,
    token: [u8; 16],
    pub(super) revision: u64,
    pub(super) mode: Mode,
    pub(super) observed: Option<i64>,
    pub(super) reason: Reason,
}

impl Control {
    fn initial(token: [u8; 16]) -> Self {
        Self {
            version: 1,
            token,
            revision: 0,
            mode: Mode::Stopped,
            observed: None,
            reason: Reason::Operator,
        }
    }

    pub(super) fn request(self, mode: Mode, reason: Reason) -> Result<Self> {
        Ok(Self {
            revision: self
                .revision
                .checked_add(1)
                .ok_or("FIDX control revision overflow")?,
            mode,
            observed: None,
            reason,
            ..self
        })
    }

    pub(super) fn observation(self, observed: Option<i64>, reason: Reason) -> Self {
        Self {
            observed,
            reason,
            ..self
        }
    }
}

fn open(path: &Path, write: bool) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .append(write)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path.join(LOG))
}

fn read(mut file: &File, token: [u8; 16]) -> Result<Control> {
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.file_attributes() & fs_scan::UNSAFE_ATTRIBUTES != 0
        || metadata.len() > MAX_LOG_BYTES
    {
        return Err("Invalid FIDX monitor control file".into());
    }
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    if information.nNumberOfLinks != 1 {
        return Err("FIDX monitor control must have a single link".into());
    }
    let count = metadata.len().min(MAX_RECORD_BYTES + 1);
    file.seek(SeekFrom::End(-(count as i64)))?;
    let mut bytes = Vec::new();
    file.take(count).read_to_end(&mut bytes)?;
    let records = bytes
        .strip_suffix(b"\n")
        .ok_or("Incomplete FIDX monitor control record")?;
    if metadata.len() > count && !records.contains(&b'\n') {
        return Err("FIDX monitor control record exceeds its limit".into());
    }
    let last = records
        .rsplit(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    let control: Control = serde_json::from_slice(last)?;
    if control.version != 1
        || control.token != token
        || control.revision == 0
        || control
            .observed
            .is_some_and(|generation| generation <= 0 || control.mode != Mode::Enabled)
    {
        return Err("FIDX monitor control does not match this scope".into());
    }
    Ok(control)
}

// Call under the managed scope lease. A partial write fails closed. It never
// falls back to a possibly revoked older request.
pub(super) fn load(path: &Path, token: [u8; 16]) -> Result<Control> {
    match open(path, false) {
        Ok(file) => read(&file, token),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Control::initial(token)),
        Err(error) => Err(error.into()),
    }
}

// Leave room for admission, reconciliation, one terminal observation, and
// both Pause and Stop. Capacity must not prevent revoking a live worker.
pub(super) fn admit(path: &Path, prior: Control) -> Result<()> {
    if prior.revision > 0
        && open(path, false)?.metadata()?.len() > MAX_LOG_BYTES - 5 * MAX_RECORD_BYTES
    {
        return Err("FIDX monitor control lacks space for safe revocation".into());
    }
    Ok(())
}

pub(super) fn save(path: &Path, prior: Control, next: Control) -> Result<()> {
    let mut bytes = serde_json::to_vec(&next)?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_RECORD_BYTES {
        return Err("FIDX monitor control record exceeds its limit".into());
    }
    if prior.revision == 0 {
        let target = Destination::open(&path.join(LOG))?;
        let mut stage = target.stage()?;
        stage.file.write_all(&bytes)?;
        stage.file.sync_all()?;
        target.publish(stage)?;
    } else {
        let mut file = open(path, true)?;
        let current = read(&file, prior.token)?;
        if current != prior {
            return Err("FIDX monitor control changed before saving".into());
        }
        if file.metadata()?.len().saturating_add(bytes.len() as u64) > MAX_LOG_BYTES {
            return Err("FIDX monitor control reached its storage limit".into());
        }
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    Ok(())
}

pub(super) struct Owner(OwnedHandle);

impl Owner {
    pub(super) fn try_acquire(token: [u8; 16]) -> Result<Option<Self>> {
        let key = u128::from_le_bytes(token);
        let name: Vec<_> = format!("Local\\ReflexCore.FidxMonitor.{key:032x}")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        match unsafe { WaitForSingleObject(HANDLE(handle.as_raw_handle()), 0) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Self(handle))),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(io::Error::last_os_error().into()),
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(HANDLE(self.0.as_raw_handle()));
        }
    }
}
