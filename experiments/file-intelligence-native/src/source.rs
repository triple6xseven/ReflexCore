use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Component, Components, Path, PathBuf, Prefix};
use windows_sys::Win32::Storage::FileSystem::{
    FileIdInfo, GetDriveTypeW, GetFileInformationByHandleEx, FILE_ATTRIBUTE_OFFLINE,
    FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_ID_INFO, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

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
    let excluded = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    if !metadata.is_dir() || metadata.file_attributes() & excluded != 0 {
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
    let mut actual = FILE_ID_INFO::default();
    let root = pins.last().expect("drive pinned");
    let result = unsafe {
        GetFileInformationByHandleEx(
            root.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut actual).cast(),
            std::mem::size_of_val(&actual) as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    if actual.VolumeSerialNumber != volume || actual.FileId.Identifier != file_id {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The indexed source directory was replaced or the volume changed",
        ));
    }
    Ok(pins)
}
