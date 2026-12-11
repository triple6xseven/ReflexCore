use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::{AsRawHandle, FromRawHandle},
};
use std::path::{Component, Components, Path, PathBuf, Prefix};
use windows_sys::Win32::Storage::FileSystem::{
    FileIdInfo, FileStandardInfo, GetDriveTypeW, GetFileInformationByHandleEx,
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_ID_INFO, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_STANDARD_INFO,
};

const UNSAFE_ATTRIBUTES: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

fn invalid_path() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "Expected an ordinary local source directory",
    )
}

fn drive(path: &Path) -> io::Result<(PathBuf, Components<'_>)> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(invalid_path());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(invalid_path());
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid_path());
    }
    Ok((PathBuf::from(format!("{}:\\", char::from(letter))), parts))
}

fn name(part: Component<'_>) -> io::Result<&OsStr> {
    let Component::Normal(name) = part else {
        return Err(invalid_path());
    };
    let text = name.to_str().ok_or_else(invalid_path)?;
    if text.ends_with([' ', '.'])
        || text
            .chars()
            .any(|c| c.is_control() || "<>:\"|?*".contains(c))
    {
        return Err(invalid_path());
    }
    Ok(name)
}

pub(crate) fn validate_path(path: &Path) -> io::Result<()> {
    for part in drive(path)?.1 {
        name(part)?;
    }
    Ok(())
}

fn open(path: &Path) -> io::Result<File> {
    // Listing access participates in Windows delete/rename sharing checks.
    let directory = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = directory.metadata()?;
    if !metadata.is_dir() || metadata.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
        return Err(invalid_path());
    }
    Ok(directory)
}

pub(crate) fn pin(path: &Path, volume: u64, file_id: [u8; 16]) -> io::Result<Vec<File>> {
    let (mut current, parts) = drive(path)?;
    let wide: Vec<_> = current.as_os_str().encode_wide().chain(Some(0)).collect();
    const DRIVE_FIXED: u32 = 3;
    if unsafe { GetDriveTypeW(wide.as_ptr()) } != DRIVE_FIXED {
        return Err(invalid_path());
    }
    // Keep each verified component pinned before opening the next one.
    let mut pins = vec![open(&current)?];
    for part in parts {
        current.push(name(part)?);
        pins.push(open(&current)?);
    }
    let root = pins.last().expect("drive pinned");
    if identity(root)? != (volume, file_id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The indexed source directory was replaced or the volume changed",
        ));
    }
    Ok(pins)
}

pub(crate) fn identity(file: &File) -> io::Result<(u64, [u8; 16])> {
    let mut actual = FILE_ID_INFO::default();
    let result = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut actual).cast(),
            std::mem::size_of_val(&actual) as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((actual.VolumeSerialNumber, actual.FileId.Identifier))
}

fn content_name(part: Component<'_>) -> io::Result<&OsStr> {
    let entry = name(part)?;
    let text = entry.to_str().ok_or_else(invalid_path)?;
    let lower = text.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or("").trim_end();
    let device = matches!(
        stem,
        "con" | "aux" | "nul" | "prn" | "conin$" | "conout$" | "clock$"
    ) || ["com", "lpt"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|suffix| {
            suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit()
                || matches!(suffix, "¹" | "²" | "³")
        })
    });
    let restricted = matches!(
        lower.as_str(),
        ".ssh"
            | ".gnupg"
            | ".aws"
            | ".azure"
            | ".kube"
            | ".password-store"
            | ".codex"
            | ".git-credentials"
            | "vault"
            | "protect"
            | "credentials"
            | "system volume information"
            | "$recycle.bin"
    );
    if device || restricted {
        return Err(invalid_path());
    }
    Ok(entry)
}

pub(crate) fn content_root(path: &Path) -> io::Result<()> {
    for part in drive(path)?.1 {
        content_name(part)?;
    }
    Ok(())
}

fn open_attributes(
    root: &Path,
    relative: &str,
    leaf: &str,
) -> io::Result<(Vec<File>, PathBuf, File)> {
    if leaf.is_empty() || leaf.contains(['/', '\\']) {
        return Err(invalid_path());
    }
    let mut path = root.to_path_buf();
    let mut parents = Vec::new();
    for part in Path::new(relative).components() {
        path.push(content_name(part)?);
        parents.push(open(&path)?);
    }
    path.push(content_name(Component::Normal(OsStr::new(leaf)))?);
    let attributes = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)?;
    ordinary_text_file(&attributes)?;
    Ok((parents, path, attributes))
}

pub(crate) fn single_link(
    directory: &File,
    leaf: &str,
    expected: (u64, [u8; 16]),
) -> io::Result<bool> {
    let file = open_leaf_attributes(directory, leaf)?;
    ordinary_text_file(&file)?;
    if identity(&file)? != expected {
        return Err(invalid_path());
    }
    let mut info = FILE_STANDARD_INFO::default();
    let result = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileStandardInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.NumberOfLinks == 1 && !info.DeletePending && !info.Directory)
}

fn open_leaf_attributes(directory: &File, leaf: &str) -> io::Result<File> {
    use windows::{
        core::PWSTR,
        Wdk::{
            Foundation::OBJECT_ATTRIBUTES,
            Storage::FileSystem::{
                NtOpenFile, FILE_NON_DIRECTORY_FILE, FILE_OPEN_REPARSE_POINT,
                FILE_SYNCHRONOUS_IO_NONALERT,
            },
        },
        Win32::{
            Foundation::{HANDLE, RtlNtStatusToDosError, OBJ_DONT_REPARSE, UNICODE_STRING},
            Storage::FileSystem::SYNCHRONIZE,
            System::IO::IO_STATUS_BLOCK,
        },
    };

    if leaf.is_empty() || leaf.contains(['/', '\\']) {
        return Err(invalid_path());
    }
    let leaf = content_name(Component::Normal(OsStr::new(leaf)))?;
    let mut name: Vec<_> = leaf.encode_wide().collect();
    let length = u16::try_from(name.len() * 2).map_err(|_| invalid_path())?;
    let object_name = UNICODE_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: PWSTR(name.as_mut_ptr()),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: HANDLE(directory.as_raw_handle()),
        ObjectName: &object_name,
        Attributes: OBJ_DONT_REPARSE,
        ..Default::default()
    };
    let mut handle = HANDLE::default();
    let mut status_block = IO_STATUS_BLOCK::default();
    // Open only the enumerated component under the held directory object. The
    // attribute read and ID check never resolve the directory path again.
    let status = unsafe {
        NtOpenFile(
            &mut handle,
            FILE_READ_ATTRIBUTES | SYNCHRONIZE.0,
            &attributes,
            &mut status_block,
            FILE_SHARE_READ,
            (FILE_NON_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT).0,
        )
    };
    if status.0 < 0 {
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(status) } as i32,
        ));
    }
    if handle.is_invalid() {
        return Err(invalid_path());
    }
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

pub(crate) fn open_content(
    root: &Path,
    relative: &str,
    leaf: &str,
) -> io::Result<(Vec<File>, File)> {
    let (parents, path, attributes) = open_attributes(root, relative, leaf)?;
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)?;
    ordinary_text_file(&file)?;
    if identity(&file)? != identity(&attributes)? {
        return Err(invalid_path());
    }
    Ok((parents, file))
}

fn ordinary_text_file(file: &File) -> io::Result<()> {
    let observed = file.metadata()?;
    if !observed.is_file() || observed.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
        return Err(invalid_path());
    }
    Ok(())
}
