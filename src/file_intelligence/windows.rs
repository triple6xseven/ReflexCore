use crate::local_files::{self, Directory, FileIdentity};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::{ffi::OsStrExt, fs::MetadataExt, io::AsRawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use windows::core::PCWSTR;
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        FileIdExtdDirectoryInfo, FileIdExtdDirectoryRestartInfo, GetDiskFreeSpaceExW,
        GetDriveTypeW, GetFileInformationByHandleEx, FILE_ID_EXTD_DIR_INFO,
    },
};

const FILETIME_UNIX_MS: i64 = 11_644_473_600_000;
pub(super) const UNSAFE_ATTRIBUTES: u32 = 0x400 | 0x1000 | 0x40000 | 0x400000;
const DIRECTORY_ATTRIBUTE: u32 = 0x10;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Observation {
    pub name: String,
    pub directory: bool,
    pub size: Option<i64>,
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub attributes: u32,
    pub identity: Option<String>,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

pub(super) fn milliseconds(ticks: i64) -> Option<i64> {
    (ticks > 0).then(|| ticks / 10_000 - FILETIME_UNIX_MS)
}

pub(super) fn fold(text: &str) -> String {
    // Preserve original spellings. Use a simple, locale-independent uppercase
    // key, without folding one code point into an unrelated multi-letter name.
    text.chars()
        .map(|c| {
            let mut mapped = c.to_uppercase();
            let first = mapped.next().unwrap_or(c);
            if mapped.next().is_none() {
                first
            } else {
                c
            }
        })
        .collect()
}

pub(super) fn excluded(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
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
    )
}

fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(Some(0)).collect()
}

pub(super) fn scope(path: &Path) -> io::Result<Directory> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err(invalid());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(invalid());
    };
    let drive = wide(OsStr::new(&format!("{}:\\", char::from(letter))));
    if unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) } != 3
        || path.components().any(
            |entry| matches!(entry, Component::Normal(name) if name.to_str().is_none_or(excluded)),
        )
    {
        return Err(invalid());
    }
    let directory = Directory::owned_parent(path)?;
    directory.check_index_path(UNSAFE_ATTRIBUTES)?;
    if canonical_scope(&directory)?
        .components()
        .any(|entry| matches!(entry, Component::Normal(name) if name.to_str().is_none_or(excluded)))
    {
        return Err(invalid());
    }
    Ok(directory)
}

pub(super) fn canonical_scope(directory: &Directory) -> io::Result<PathBuf> {
    let mapped = directory.physical()?;
    let text = mapped.to_str().ok_or_else(invalid)?;
    let normal = text.strip_prefix(r"\\?\").ok_or_else(invalid)?;
    Ok(PathBuf::from(normal))
}

pub(super) fn physical_file_id(identity: FileIdentity) -> (String, String) {
    let (volume, id) = identity.parts();
    (format!("{volume:016x}"), hex_id(id))
}

pub(super) fn hex_id(id: [u8; 16]) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(32);
    for byte in id {
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

pub(super) fn observe_handle(name: String, handle: &File) -> io::Result<Observation> {
    let metadata = handle.metadata()?;
    if metadata.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
        return Err(invalid());
    }
    Ok(observe_metadata(
        name,
        &metadata,
        local_files::object_identity(handle)
            .ok()
            .map(|id| physical_file_id(id).1),
    ))
}

fn observe_metadata(
    name: String,
    metadata: &fs::Metadata,
    identity: Option<String>,
) -> Observation {
    Observation {
        name,
        directory: metadata.is_dir(),
        size: if metadata.is_file() {
            i64::try_from(metadata.file_size()).ok()
        } else {
            None
        },
        created: milliseconds(metadata.creation_time() as i64),
        modified: milliseconds(metadata.last_write_time() as i64),
        attributes: metadata.file_attributes(),
        identity,
    }
}

pub(super) fn open_directory(path: &Path) -> io::Result<File> {
    let file = local_files::open_directory(path, true)?;
    if file.metadata()?.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
        return Err(invalid());
    }
    Ok(file)
}

pub(super) fn capacity(directory: &Directory) -> (Option<u64>, Option<u64>) {
    let chars = wide(directory.path.as_os_str());
    let mut total = 0;
    let mut free = 0;
    match unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(chars.as_ptr()),
            None,
            Some(&mut total),
            Some(&mut free),
        )
    } {
        Ok(()) => (Some(total), Some(free)),
        Err(_) => (None, None),
    }
}

pub(super) enum Child {
    Entry(Observation),
    Skipped,
}

pub(super) struct Entries {
    fd: File,
    scan: Reader,
}

enum Reader {
    Native {
        buffer: Box<[u64]>,
        offset: usize,
        first: bool,
    },
    Fallback(fs::ReadDir),
    End,
}

impl Entries {
    pub fn new(fd: File) -> Self {
        Self {
            fd,
            scan: Reader::Native {
                buffer: vec![0; 8192].into_boxed_slice(),
                offset: usize::MAX,
                first: true,
            },
        }
    }

    pub(super) fn handle(&self) -> &File {
        &self.fd
    }

    pub fn next(&mut self, path: &Path) -> io::Result<Option<Child>> {
        loop {
            let (name, entry) = match &mut self.scan {
                Reader::Native {
                    buffer,
                    offset,
                    first,
                } => {
                    let bytes = buffer.len() * size_of::<u64>();
                    if *offset == usize::MAX {
                        buffer.fill(0);
                        let outcome = unsafe {
                            GetFileInformationByHandleEx(
                                HANDLE(self.fd.as_raw_handle()),
                                if *first {
                                    FileIdExtdDirectoryRestartInfo
                                } else {
                                    FileIdExtdDirectoryInfo
                                },
                                buffer.as_mut_ptr().cast(),
                                bytes as u32,
                            )
                        };
                        if let Err(error) = outcome {
                            match error.code().0 as u32 {
                                0x80070012 => {
                                    self.scan = Reader::End;
                                    return Ok(None);
                                }
                                0x80070001 | 0x80070032 | 0x80070057 if *first => {
                                    self.scan = Reader::Fallback(fs::read_dir(path)?);
                                    continue;
                                }
                                _ => return Err(io::Error::from(error)),
                            }
                        }
                        *first = false;
                        *offset = 0;
                    }
                    const NAME_OFFSET: usize = offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);
                    if *offset % size_of::<u64>() != 0
                        || *offset > bytes.saturating_sub(size_of::<FILE_ID_EXTD_DIR_INFO>())
                    {
                        return Err(invalid());
                    }
                    let pointer = unsafe { buffer.as_ptr().cast::<u8>().add(*offset) };
                    let entry = unsafe { &*pointer.cast::<FILE_ID_EXTD_DIR_INFO>() };
                    let advance = entry.NextEntryOffset as usize;
                    let len = entry.FileNameLength as usize;
                    if len == 0
                        || len % 2 != 0
                        || len > bytes - *offset - NAME_OFFSET
                        || (advance != 0
                            && (advance < NAME_OFFSET + len || advance >= bytes - *offset))
                    {
                        return Err(invalid());
                    }
                    let name = String::from_utf16(unsafe {
                        std::slice::from_raw_parts(pointer.add(NAME_OFFSET).cast::<u16>(), len / 2)
                    });
                    *offset = if advance == 0 {
                        usize::MAX
                    } else {
                        *offset + advance
                    };
                    let Ok(name) = name else {
                        return Ok(Some(Child::Skipped));
                    };
                    let flags = entry.FileAttributes;
                    let is_dir = flags & DIRECTORY_ATTRIBUTE != 0;
                    let id = entry.FileId.Identifier;
                    let observation = Observation {
                        name: name.clone(),
                        directory: is_dir,
                        size: (!is_dir && entry.EndOfFile >= 0).then_some(entry.EndOfFile),
                        attributes: flags,
                        created: milliseconds(entry.CreationTime),
                        modified: milliseconds(entry.LastWriteTime),
                        identity: (id != [0; 16]).then(|| hex_id(id)),
                    };
                    (name, observation)
                }
                Reader::Fallback(reader) => {
                    let Some(entry) = reader.next().transpose()? else {
                        self.scan = Reader::End;
                        return Ok(None);
                    };
                    let Ok(name) = entry.file_name().into_string() else {
                        return Ok(Some(Child::Skipped));
                    };
                    let Ok(metadata) = entry.metadata() else {
                        return Ok(Some(Child::Skipped));
                    };
                    (name.clone(), observe_metadata(name, &metadata, None))
                }
                Reader::End => return Ok(None),
            };
            if name == "." || name == ".." {
                continue;
            }
            if entry.attributes & UNSAFE_ATTRIBUTES != 0
                || excluded(&name)
                || !local_files::index_name(&name)
            {
                return Ok(Some(Child::Skipped));
            }
            return Ok(Some(Child::Entry(entry)));
        }
    }
}
