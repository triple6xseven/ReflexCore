use std::{
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, PathBuf, Prefix},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            FileDispositionInfo, FileIdInfo, FileRenameInfo, FileStandardInfo, GetDriveTypeW,
            GetFileInformationByHandleEx, GetFinalPathNameByHandleW, SetFileInformationByHandle,
            FILE_DISPOSITION_INFO, FILE_ID_INFO, FILE_NAME_NORMALIZED, FILE_RENAME_INFO,
            FILE_STANDARD_INFO,
        },
    },
};

const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const READ_ATTRIBUTES: u32 = 0x80;
const REPARSE: u32 = 0x400;
// Reparse, offline, recall on open and recall on data access.
pub(crate) const UNSAFE_ATTRIBUTES: u32 = REPARSE | 0x1000 | 0x40000 | 0x400000;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}
fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(Some(0)).collect()
}

pub(super) fn physical(file: &File) -> io::Result<PathBuf> {
    let mut buf = vec![0; 512];
    loop {
        let size = unsafe {
            GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut buf, FILE_NAME_NORMALIZED)
        } as usize;
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        if size < buf.len() {
            return Ok(PathBuf::from(OsString::from_wide(&buf[..size])));
        }
        if size > 32768 {
            return Err(invalid());
        }
        buf.resize(size + 1, 0);
    }
}
fn safe_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p).is_some_and(|n| {
            n.len() == 1 && n.as_bytes()[0].is_ascii_digit() || matches!(n, "¹" | "²" | "³")
        })
    });
    !device
        && !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*".contains(c))
}
pub(crate) fn index_name(name: &str) -> bool {
    safe_name(name) && !name.contains(['\\', '/'])
}
pub(super) fn relative(s: &str) -> io::Result<PathBuf> {
    if s.len() > 1024 || !s.split(['/', '\\']).all(safe_name) {
        return Err(invalid());
    }
    Ok(PathBuf::from(s))
}

// Normal drive paths only. Inspect each component without following reparse points.
// Owned fixture preparation also requests list access to make rename denial effective.
pub(super) struct Directory {
    pub path: PathBuf,
    _pins: Vec<File>,
}
impl Directory {
    pub fn local(path: &Path) -> io::Result<Self> {
        Self::open_path(path, false)
    }

    pub(crate) fn owned_parent(path: &Path) -> io::Result<Self> {
        Self::open_path(path, true)
    }

    fn open_path(path: &Path, protect_rename: bool) -> io::Result<Self> {
        let mut parts = path.components();
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return Err(invalid());
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return Err(invalid());
        };
        if parts.next() != Some(Component::RootDir) {
            return Err(invalid());
        }
        let root = PathBuf::from(format!("{}:\\", char::from(letter)));
        let drive = wide(root.as_os_str());
        if !matches!(unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) }, 2 | 3 | 6) {
            return Err(invalid());
        }
        let mut dir = Self {
            path: root,
            _pins: Vec::new(),
        };
        dir.pin(protect_rename)?;
        for part in parts {
            dir.descend(part, protect_rename)?;
        }
        Ok(dir)
    }
    /// Create a single directory and retain the handle to that exact new object.
    pub(crate) fn create_child(mut self, name: &str) -> io::Result<Self> {
        use windows::{
            core::PWSTR,
            Wdk::{
                Foundation::OBJECT_ATTRIBUTES,
                Storage::FileSystem::{
                    NtCreateFile, FILE_CREATE, FILE_DIRECTORY_FILE, FILE_SYNCHRONOUS_IO_NONALERT,
                },
            },
            Win32::{
                Foundation::{RtlNtStatusToDosError, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE, UNICODE_STRING},
                Storage::FileSystem::{
                    FILE_ATTRIBUTE_NORMAL, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
                    FILE_SHARE_READ, SYNCHRONIZE,
                },
                System::IO::IO_STATUS_BLOCK,
            },
        };

        if !safe_name(name) || name.contains(['\\', '/']) {
            return Err(invalid());
        }
        let parent = self._pins.last().ok_or_else(invalid)?;
        let mut wide_name: Vec<u16> = name.encode_utf16().collect();
        let length = u16::try_from(wide_name.len() * 2).map_err(|_| invalid())?;
        let native_name = UNICODE_STRING {
            Length: length,
            MaximumLength: length,
            Buffer: PWSTR(wide_name.as_mut_ptr()),
        };
        let attributes = OBJECT_ATTRIBUTES {
            Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: HANDLE(parent.as_raw_handle()),
            ObjectName: &native_name,
            Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
            ..Default::default()
        };
        let mut handle = HANDLE::default();
        let mut status_block = IO_STATUS_BLOCK::default();
        // FILE_CREATE refuses a collision. Sharing blocks writes and renames of
        // the created directory while the fixture uses it.
        let status = unsafe {
            NtCreateFile(
                &mut handle,
                FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
                &attributes,
                &mut status_block,
                None,
                FILE_ATTRIBUTE_NORMAL,
                FILE_SHARE_READ,
                FILE_CREATE,
                FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT,
                None,
                0,
            )
        };
        if status.0 < 0 {
            return Err(io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(status) } as i32));
        }
        if handle.is_invalid() {
            return Err(invalid());
        }
        self.path.push(name);
        self._pins.push(unsafe { File::from_raw_handle(handle.0) });
        Ok(self)
    }

    pub(crate) fn finish_child_setup(&mut self) -> io::Result<()> {
        // Once the first write is complete, allow ordinary sibling publication.
        // Overlap handles so the directory has no rename window.
        let protected = self._pins.last_mut().ok_or_else(invalid)?;
        let shared = open_directory(&self.path, true)?;
        if object_identity(&shared)? != object_identity(protected)? {
            return Err(invalid());
        }
        *protected = shared;
        Ok(())
    }

    pub(crate) fn remove_created_child(&mut self) -> io::Result<()> {
        // Keep the ancestors pinned when upgrading the child handle to DELETE.
        // Match the creation handle before marking the empty directory.
        let child = self._pins.pop().ok_or_else(invalid)?;
        let original = object_identity(&child)?;
        drop(child);
        let handle = OpenOptions::new()
            .read(true)
            .access_mode(READ_ATTRIBUTES | 0x0001_0000)
            .share_mode(1)
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(&self.path)?;
        let metadata = handle.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & REPARSE != 0
            || object_identity(&handle)? != original
        {
            return Err(invalid());
        }
        mark_for_removal(&handle)
    }

    pub(crate) fn is_ntfs(&self) -> io::Result<bool> {
        use windows::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;
        let mut name = [0u16; 32];
        let dir = HANDLE(self.index_handle()?.as_raw_handle());
        unsafe { GetVolumeInformationByHandleW(dir, None, None, None, None, Some(&mut name)) }
            .map_err(io::Error::from)?;
        Ok(name.starts_with(&[78, 84, 70, 83, 0]))
    }
    pub(crate) fn require_ntfs(&self) -> io::Result<()> {
        self.is_ntfs()?.then_some(()).ok_or_else(invalid)
    }
    pub(crate) fn index_handle(&self) -> io::Result<&File> {
        self._pins.last().ok_or_else(invalid)
    }
    pub(crate) fn check_index_path(&self, excluded_attributes: u32) -> io::Result<()> {
        for pin in &self._pins {
            if pin.metadata()?.file_attributes() & excluded_attributes != 0 {
                return Err(invalid());
            }
        }
        Ok(())
    }
    pub fn physical(&self) -> io::Result<PathBuf> {
        physical(self._pins.last().ok_or_else(invalid)?)
    }
    fn pin(&mut self, protect_rename: bool) -> io::Result<()> {
        self._pins.push(open_directory(&self.path, protect_rename)?);
        Ok(())
    }
    fn descend(&mut self, part: Component<'_>, protect_rename: bool) -> io::Result<()> {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        if !name.to_str().is_some_and(safe_name) {
            return Err(invalid());
        }
        self.path.push(name);
        self.pin(protect_rename)
    }
    pub fn child_parent(&self, path: &Path) -> io::Result<Self> {
        let mut dir = Self {
            path: self.path.clone(),
            _pins: Vec::new(),
        };
        for part in path.parent().ok_or_else(invalid)?.components() {
            dir.descend(part, false)?;
        }
        Ok(dir)
    }
}
pub(crate) fn open_directory(path: &Path, protect_rename: bool) -> io::Result<File> {
    use windows::Win32::Storage::FileSystem::FILE_LIST_DIRECTORY;
    let file = if protect_rename {
        OpenOptions::new()
            .read(true)
            .access_mode(READ_ATTRIBUTES | FILE_LIST_DIRECTORY.0)
            .share_mode(3) // Share read and write, excluding rename/delete.
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(path)?
    } else {
        open(path, false, 1)?
    };
    let metadata = file.metadata()?;
    if !metadata.is_dir() || metadata.file_attributes() & REPARSE != 0 {
        return Err(invalid());
    }
    Ok(file)
}

/// Check a bounded, already pinned input without accepting a path or reopening it.
/// The caller binds identity and maps any read or digest mismatch to its own error.
pub(crate) fn verify_sha256(
    file: &mut File,
    bytes: u64,
    digest: &str,
    failure: &'static str,
    check: impl Fn() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Seek};
    let mut hash = Sha256::new();
    let mut buf = [0; 32768];
    let mut left = usize::try_from(bytes).map_err(|_| failure)?;
    while left > 0 {
        check()?;
        let count = left.min(buf.len());
        file.read_exact(&mut buf[..count]).map_err(|_| failure)?;
        hash.update(&buf[..count]);
        left -= count;
    }
    check()?;
    if file.read(&mut [0]).map_err(|_| failure)? != 0
        || format!("{:x}", hash.finalize()) != digest
    {
        return Err(failure);
    }
    file.rewind().map_err(|_| failure)?;
    Ok(())
}

pub(super) fn open(path: &Path, read: bool, share: u32) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
        .share_mode(share);
    if !read {
        options.access_mode(READ_ATTRIBUTES);
    }
    let file = options.open(path)?;
    if file.metadata()?.file_attributes() & REPARSE != 0 {
        return Err(invalid());
    }
    Ok(file)
}
pub(super) fn target(path: &Path) -> io::Result<(Directory, PathBuf)> {
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .filter(|s| safe_name(s))
        .ok_or_else(invalid)?;
    let parent = Directory::local(path.parent().ok_or_else(invalid)?)?;
    let path = parent.path.join(name);
    Ok((parent, path))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileIdentity(u64, [u8; 16]);

impl FileIdentity {
    pub(crate) fn parts(self) -> (u64, [u8; 16]) {
        (self.0, self.1)
    }
}

pub(crate) fn standard_info(file: &File) -> io::Result<FILE_STANDARD_INFO> {
    let mut info = FILE_STANDARD_INFO::default();
    // The buffer matches FileStandardInfo. The caller retains the file handle.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileStandardInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    }
    .map_err(io::Error::from)?;
    Ok(info)
}

pub(crate) fn unique_link(file: &File) -> io::Result<bool> {
    Ok(standard_info(file)?.NumberOfLinks == 1)
}

pub(crate) fn ordinary_single_link(file: &File) -> io::Result<bool> {
    let metadata = file.metadata()?;
    Ok(metadata.is_file()
        && metadata.file_attributes() & UNSAFE_ATTRIBUTES == 0
        && unique_link(file)?)
}

pub(crate) fn file_identity(file: &File) -> io::Result<FileIdentity> {
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    object_identity(file)
}

pub(crate) fn object_identity(file: &File) -> io::Result<FileIdentity> {
    let mut info = FILE_ID_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    }
    .map_err(io::Error::from)?;
    if info.FileId.Identifier == [0; 16] {
        return Err(invalid());
    }
    Ok(FileIdentity(info.VolumeSerialNumber, info.FileId.Identifier))
}

fn mark_for_removal(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    }
    .map_err(io::Error::from)
}

pub(crate) fn remove_witnessed_file(path: &Path, expected: FileIdentity) -> io::Result<()> {
    let (_parent, path) = target(path)?;
    let handle = OpenOptions::new()
        .read(true)
        .access_mode(READ_ATTRIBUTES | 0x0001_0000) // DELETE
        .share_mode(1)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(&path)?;
    if handle.metadata()?.file_attributes() & REPARSE != 0 || file_identity(&handle)? != expected {
        return Err(invalid());
    }
    mark_for_removal(&handle)
}

/// Holds exclusive write and rename authority over a newly created artifact.
/// Independent readers must share read, write and delete with this handle.
pub(crate) struct StagedFile {
    pub file: File,
    pub path: PathBuf,
    published: bool,
}

impl StagedFile {
    pub(crate) fn create(path: PathBuf) -> io::Result<Self> {
        let file = Self::open_new(&path, 0)?;
        Ok(Self { file, path, published: false })
    }

    pub(crate) fn temporary(path: &Path) -> io::Result<File> {
        use windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
        Self::open_new(path, FILE_FLAG_DELETE_ON_CLOSE.0)
    }

    fn open_new(path: &Path, flags: u32) -> io::Result<File> {
        OpenOptions::new()
            .custom_flags(flags)
            .access_mode(0xC0010000) // Generic read/write plus DELETE for handle-based publication.
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(1)
            .open(path)
    }

    pub(crate) fn publish(&mut self, output: &Path) -> io::Result<()> {
        self.rename_open_file(output, false)
    }

    /// Only fixed adjacent private records can be replaced. No operation
    /// accepts an arbitrary replacement target from a caller.
    pub(crate) fn commit_media_history(&mut self) -> io::Result<()> {
        self.rename_open_file(&self.path.with_file_name("queue.bin"), true)
    }

    pub(crate) fn commit_subject_cache(&mut self, replacing: bool) -> io::Result<()> {
        self.rename_open_file(&self.path.with_file_name("subject-cache.bin"), replacing)
    }

    fn rename_open_file(&mut self, output: &Path, replace: bool) -> io::Result<()> {
        // Every publication must remain in the stage's own validated local
        // directory, regardless of the path length or replacement mode.
        let (parent, normal) = target(output)?;
        if self.path.parent() != Some(&parent.path) {
            return Err(invalid());
        }
        let mut name: Vec<_> = normal.as_os_str().encode_wide().collect();
        // FileRenameInfo still applies MAX_PATH to an ordinary DOS name.
        // Only the validated, pinned local name may receive a verbatim prefix.
        if name.len() >= 260 {
            name = r"\\?\".encode_utf16().chain(name).collect();
        }
        let size = std::mem::size_of::<FILE_RENAME_INFO>() + name.len() * 2;
        let mut words = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let record = words.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // Only internal media records allow replacement. The flexible
        // UTF-16 name stays inside the allocation until the system call returns.
        unsafe {
            (*record).Anonymous.ReplaceIfExists = replace;
            (*record).FileNameLength = (name.len() * 2) as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                std::ptr::addr_of_mut!((*record).FileName).cast::<u16>(),
                name.len(),
            );
            SetFileInformationByHandle(
                HANDLE(self.file.as_raw_handle()),
                FileRenameInfo,
                record.cast(),
                size as u32,
            )
        }
        .map_err(io::Error::from)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.published {
            let _ = mark_for_removal(&self.file);
        }
    }
}

/// Pin each parent before opening the leaf. The handle denies writes and
/// replacement until the caller finishes reading the same regular file.
pub(crate) fn open_for_readback(path: &Path) -> io::Result<File> {
    let (_pin, path) = target(path)?;
    let file = open(&path, true, 1)?;
    if !file.metadata()?.is_file() {
        return Err(invalid());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn short_publication_cannot_leave_its_own_directory() -> io::Result<()> {
        let root = Directory::owned_parent(&std::env::temp_dir())?;
        let fixture = root
            .path
            .join(format!("reflex-stage-{}", crate::task_integrity::run_id()));
        // The distinct short-path case must exercise the formerly unchecked arm.
        let other = fixture.join("other");
        let redirect = other.join("result.txt");
        assert!(redirect.as_os_str().encode_wide().count() < 260);
        fs::create_dir(&fixture)?;
        fs::create_dir(&other)?;
        let stage_path = fixture.join("stage.tmp");
        let output = fixture.join("result.txt");
        let mut stage = StagedFile::create(stage_path.clone())?;
        stage.file.write_all(b"owned bytes")?;
        let blocked = stage.publish(&redirect).is_err();
        let ordinary = if blocked {
            stage.publish(&output).is_ok()
        } else {
            false
        };
        drop(stage);
        let observed = fs::read(&output).ok();
        let foreign_exists = redirect.try_exists()?;
        if foreign_exists {
            fs::remove_file(redirect)?;
        }
        if output.try_exists()? {
            fs::remove_file(output)?;
        }
        fs::remove_dir(other)?;
        fs::remove_dir(fixture)?;
        assert!(blocked, "short cross-directory publication reached the OS");
        assert!(!foreign_exists);
        assert!(ordinary);
        assert_eq!(observed.as_deref(), Some(&b"owned bytes"[..]));
        Ok(())
    }
}
