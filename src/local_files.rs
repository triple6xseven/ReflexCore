use std::{
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            FileDispositionInfo, FileIdInfo, FileRenameInfo, GetDriveTypeW,
            GetFileInformationByHandleEx, GetFinalPathNameByHandleW, SetFileInformationByHandle,
            FILE_DISPOSITION_INFO, FILE_ID_INFO, FILE_NAME_NORMALIZED, FILE_RENAME_INFO,
        },
    },
};

const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
const READ_ATTRIBUTES: u32 = 0x80;
const REPARSE: u32 = 0x400;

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
pub(super) fn relative(s: &str) -> io::Result<PathBuf> {
    if s.len() > 1024 || !s.split(['/', '\\']).all(safe_name) {
        return Err(invalid());
    }
    Ok(PathBuf::from(s))
}

// Normal drive paths only. Inspect each component without following reparse points
// and retain directory handles without write/delete sharing until inspection ends.
pub(super) struct Directory {
    pub path: PathBuf,
    _pins: Vec<File>,
}
impl Directory {
    pub fn local(path: &Path) -> io::Result<Self> {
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
        dir.pin()?;
        for part in parts {
            dir.descend(part)?;
        }
        Ok(dir)
    }
    pub(crate) fn require_ntfs(&self)->io::Result<()> {
        use windows::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;
        let mut name=[0u16;32];
        let dir=self._pins.last().ok_or_else(invalid)?;
        unsafe {GetVolumeInformationByHandleW(HANDLE(dir.as_raw_handle()),None,None,None,None,Some(&mut name))}.map_err(|_|invalid())?;
        if !name.starts_with(&[78,84,70,83,0]) { return Err(invalid()); }
        Ok(())
    }
    pub fn physical(&self) -> io::Result<PathBuf> {
        physical(self._pins.last().ok_or_else(invalid)?)
    }
    fn pin(&mut self) -> io::Result<()> {
        let file = open(&self.path, false, 1)?;
        if !file.metadata()?.is_dir() {
            return Err(invalid());
        }
        self._pins.push(file);
        Ok(())
    }
    fn descend(&mut self, part: Component<'_>) -> io::Result<()> {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        if !name.to_str().is_some_and(safe_name) {
            return Err(invalid());
        }
        self.path.push(name);
        self.pin()
    }
    pub fn child_parent(&self, path: &Path) -> io::Result<Self> {
        let mut dir = Self {
            path: self.path.clone(),
            _pins: Vec::new(),
        };
        for part in path.parent().ok_or_else(invalid)?.components() {
            dir.descend(part)?;
        }
        Ok(dir)
    }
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

pub(crate) fn file_identity(file: &File) -> io::Result<FileIdentity> {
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
    if info.FileId.Identifier == [0; 16] || !file.metadata()?.is_file() {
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
        let file = OpenOptions::new()
            .access_mode(0xC0010000) // Generic read/write plus DELETE for handle-based rename.
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(1)
            .open(&path)?;
        Ok(Self { file, path, published: false })
    }

    pub(crate) fn publish(&mut self, output: &Path) -> io::Result<()> {
        let name: Vec<_> = output.as_os_str().encode_wide().collect();
        let size = std::mem::size_of::<FILE_RENAME_INFO>() + name.len() * 2;
        let mut words = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let record = words.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // Aligned zeroed storage leaves ReplaceIfExists false. The flexible
        // UTF-16 name stays inside the allocation until the system call returns.
        unsafe {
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
