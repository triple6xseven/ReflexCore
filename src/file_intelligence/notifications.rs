use super::windows as filesystem;
use crate::local_files;
use std::cell::UnsafeCell;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::{
    ffi::OsStringExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use std::path::PathBuf;
use std::ptr::{addr_of, addr_of_mut};
use std::time::Duration;
use windows::Win32::{
    Foundation::{
        ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_NOTIFY_ENUM_DIR, HANDLE, WAIT_FAILED,
        WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_OVERLAPPED,
        FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_CREATION,
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SECURITY, FILE_NOTIFY_CHANGE_SIZE, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, ReadDirectoryChangesW,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Threading::{CreateEventW, ResetEvent, WaitForSingleObject},
    },
};
use windows::core::{HRESULT, PCWSTR};

const BUFFER_BYTES: usize = 64 * 1024;
const HEADER_BYTES: usize = 12;

#[derive(Debug)]
pub(super) enum ChangeBatch {
    Idle,
    Lost,
    Events(Vec<Change>),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub action: u32,
    pub path: PathBuf,
}

struct Request {
    overlapped: OVERLAPPED,
    buffer: [u32; BUFFER_BYTES / 4],
}

pub(super) struct Watcher {
    directory: File,
    event: OwnedHandle,
    // Win32 keeps these addresses through completion. UnsafeCell permits the
    // kernel to write them while the owning Rust value is borrowed.
    request: Box<UnsafeCell<Request>>,
    pending: bool,
    initial_loss: bool,
}

impl Watcher {
    pub fn open(pinned: local_files::Directory) -> io::Result<Self> {
        let identity = local_files::object_identity(pinned.index_handle()?)?;
        let directory = OpenOptions::new()
            .read(true)
            .access_mode((FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES).0)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags(
                (FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OVERLAPPED)
                    .0,
            )
            .open(pinned.physical()?)?;
        let metadata = directory.metadata()?;
        if !metadata.is_dir()
            || metadata.file_attributes() & filesystem::UNSAFE_ATTRIBUTES != 0
            || local_files::object_identity(&directory)? != identity
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "The watch directory changed before registration",
            ));
        }

        let event =
            unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map_err(io::Error::from)?;
        let event = unsafe { OwnedHandle::from_raw_handle(event.0) };
        let mut watcher = Self {
            directory,
            event,
            request: Box::new(UnsafeCell::new(Request {
                overlapped: OVERLAPPED::default(),
                buffer: [0; BUFFER_BYTES / 4],
            })),
            pending: false,
            initial_loss: false,
        };
        watcher.initial_loss = watcher.arm()?;
        // The long-lived handle shares delete. The temporary path pins are only
        // needed until the first request is queued.
        drop(pinned);
        Ok(watcher)
    }

    fn directory_handle(&self) -> HANDLE {
        HANDLE(self.directory.as_raw_handle())
    }

    fn event_handle(&self) -> HANDLE {
        HANDLE(self.event.as_raw_handle())
    }

    fn overlapped(&self) -> *mut OVERLAPPED {
        unsafe { addr_of_mut!((*self.request.get()).overlapped) }
    }

    fn arm(&mut self) -> io::Result<bool> {
        debug_assert!(!self.pending);
        let mut lost = false;
        loop {
            let event = self.event_handle();
            unsafe { ResetEvent(event) }.map_err(io::Error::from)?;
            let request = self.request.get();
            let overlapped = self.overlapped();
            // The previous request has completed, so the kernel has released
            // the request and its buffer.
            let result = unsafe {
                overlapped.write(OVERLAPPED {
                    hEvent: event,
                    ..OVERLAPPED::default()
                });
                ReadDirectoryChangesW(
                    self.directory_handle(),
                    addr_of_mut!((*request).buffer).cast(),
                    BUFFER_BYTES as u32,
                    true,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_ATTRIBUTES
                        | FILE_NOTIFY_CHANGE_SIZE
                        | FILE_NOTIFY_CHANGE_CREATION
                        | FILE_NOTIFY_CHANGE_LAST_WRITE
                        | FILE_NOTIFY_CHANGE_SECURITY,
                    None,
                    Some(overlapped),
                    None,
                )
            };
            match result {
                Ok(()) => {}
                Err(error) if error.code() == HRESULT::from_win32(ERROR_IO_PENDING.0) => {}
                Err(error)
                    if !lost && error.code() == HRESULT::from_win32(ERROR_NOTIFY_ENUM_DIR.0) =>
                {
                    // Retry registration once before returning the loss. A
                    // second failure is a watcher error, not a live state.
                    lost = true;
                    continue;
                }
                Err(error) => return Err(error.into()),
            }
            self.pending = true;
            return Ok(lost);
        }
    }

    pub fn wait(&mut self, timeout: Duration) -> io::Result<ChangeBatch> {
        if std::mem::take(&mut self.initial_loss) {
            return Ok(ChangeBatch::Lost);
        }
        let millis = timeout.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        match unsafe { WaitForSingleObject(self.event_handle(), millis) } {
            WAIT_TIMEOUT => return Ok(ChangeBatch::Idle),
            WAIT_FAILED => return Err(io::Error::last_os_error()),
            WAIT_OBJECT_0 => {}
            _ => {
                return Err(io::Error::other(
                    "Unexpected directory notification wait result",
                ));
            }
        }

        let mut transferred = 0;
        let result = unsafe {
            GetOverlappedResult(
                self.directory_handle(),
                self.overlapped(),
                &mut transferred,
                false,
            )
        };
        if let Err(error) = &result {
            if error.code() == HRESULT::from_win32(ERROR_IO_INCOMPLETE.0) {
                // Keep the request live for the cancellation path.
                return Err(io::Error::other("Directory notification did not complete"));
            }
        }
        self.pending = false;
        let batch = match result {
            Ok(()) if transferred > 0 && (transferred as usize) <= BUFFER_BYTES => {
                let bytes = unsafe {
                    std::slice::from_raw_parts(
                        addr_of!((*self.request.get()).buffer).cast::<u8>(),
                        transferred as usize,
                    )
                };
                decode(bytes).map_or(ChangeBatch::Lost, ChangeBatch::Events)
            }
            Ok(()) => ChangeBatch::Lost,
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NOTIFY_ENUM_DIR.0) => {
                ChangeBatch::Lost
            }
            Err(error) => return Err(error.into()),
        };
        // Rearm before the caller reconciles. Windows queues changes between
        // calls on this handle and reports a loss if the queue fills.
        if self.arm()? {
            Ok(ChangeBatch::Lost)
        } else {
            Ok(batch)
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if self.pending {
            let handle = self.directory_handle();
            let overlapped = self.overlapped();
            let mut transferred = 0;
            unsafe {
                // Cancellation is a request. Wait for completion before
                // releasing memory retained by the kernel.
                let _ = CancelIoEx(handle, Some(overlapped));
                let _ = GetOverlappedResult(handle, overlapped, &mut transferred, true);
            }
        }
    }
}

fn word(bytes: &[u8], start: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(start..start + 4)?.try_into().ok()?,
    ))
}

fn decode(mut bytes: &[u8]) -> Option<Vec<Change>> {
    let mut changes = Vec::new();
    loop {
        let next = word(bytes, 0)? as usize;
        let action = word(bytes, 4)?;
        let name_bytes = word(bytes, 8)? as usize;
        if !(1..=5).contains(&action) || name_bytes == 0 || name_bytes % 2 != 0 {
            return None;
        }
        let end = HEADER_BYTES.checked_add(name_bytes)?;
        let name: Vec<_> = bytes
            .get(HEADER_BYTES..end)?
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        if name.contains(&0) {
            return None;
        }
        changes.push(Change {
            action,
            path: PathBuf::from(OsString::from_wide(&name)),
        });
        if next == 0 {
            return (bytes.len() - end < 4).then_some(changes);
        }
        if next < end || next % 4 != 0 {
            return None;
        }
        bytes = bytes.get(next..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(action: u32, name: &str, has_next: bool) -> Vec<u8> {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let size = (HEADER_BYTES + name.len() + 3) & !3;
        let next = if has_next { size as u32 } else { 0 };
        let mut bytes = next.to_le_bytes().to_vec();
        bytes.extend(action.to_le_bytes());
        bytes.extend((name.len() as u32).to_le_bytes());
        bytes.extend(name);
        bytes.resize(size, 0);
        bytes
    }

    #[test]
    fn watches_changes_to_creation_time_without_content_or_write_time_changes() -> io::Result<()> {
        use std::{fs, os::windows::fs::FileTimesExt, time::SystemTime};
        use windows::Win32::Storage::FileSystem::{FILE_ACTION_MODIFIED, FILE_WRITE_ATTRIBUTES};

        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("reflex-watch-time-{}-{nonce}", std::process::id()));
        fs::create_dir(&root)?;
        let name = "fixture.txt";
        let path = root.join(name);
        // Close creation before subscribing; the only mutation after arming
        // changes creation time, not the contents, file name or modification time.
        drop(File::create_new(&path)?);
        let sample = (|| -> io::Result<_> {
            let file = OpenOptions::new()
                .read(true)
                .access_mode((FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES).0)
                .open(&path)?;
            let before = file.metadata()?;
            let created = before.created()? - Duration::from_secs(86_400);
            let mut watcher = Watcher::open(local_files::Directory::local(&root)?)?;
            file.set_times(fs::FileTimes::new().set_created(created))?;
            let after = file.metadata()?;
            drop(file);
            let batch = watcher.wait(Duration::from_secs(10))?;
            Ok((created, before, after, batch))
        })();
        // Non-recursive cleanup of the two test-created entries only.
        fs::remove_file(path)?;
        fs::remove_dir(root)?;
        let (created, before, after, batch) = sample?;
        assert_eq!(after.created()?, created);
        assert_eq!(after.modified()?, before.modified()?);
        assert_eq!(after.len(), before.len());
        assert!(
            matches!(batch, ChangeBatch::Events(events) if events.iter().any(|e|
            e.action == FILE_ACTION_MODIFIED.0 && e.path == std::path::Path::new(name)))
        );
        Ok(())
    }

    #[test]
    fn keeps_both_rename_paths_and_unicode_spelling() {
        let mut bytes = record(4, "Old\\Café.txt", true);
        bytes.extend(record(5, "New\\Ä文.txt", false));
        assert_eq!(
            decode(&bytes).unwrap(),
            [
                Change {
                    action: 4,
                    path: "Old\\Café.txt".into()
                },
                Change {
                    action: 5,
                    path: "New\\Ä文.txt".into()
                },
            ],
        );
    }

    #[test]
    fn rejects_the_whole_batch_when_a_record_is_malformed() {
        let mut bytes = record(1, "one", true);
        let first = bytes.len();
        bytes.extend(record(2, "two", false));
        bytes[first + 8..first + 12].copy_from_slice(&7_u32.to_le_bytes());
        assert!(decode(&bytes).is_none());
        assert!(decode(&record(9, "bad action", false)).is_none());
        assert!(decode(&record(1, "null\0name", false)).is_none());
        assert!(decode(&record(1, "missing next", true)).is_none());
        assert!(decode(&[]).is_none());
    }
}
