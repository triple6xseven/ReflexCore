use std::fs::{File, OpenOptions};
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Path, PathBuf};
use std::ptr::{copy_nonoverlapping, null_mut};
use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE},
    Storage::FileSystem::{
        FileDispositionInfo, FileRenameInfo, GetDiskFreeSpaceExW, SetFileInformationByHandle,
        DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_RENAME_INFO, FILE_SHARE_READ,
        FILE_SHARE_WRITE,
    },
};

use crate::stage_slot::STAGE_SUFFIX;

pub(crate) fn is_stage(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(STAGE_SUFFIX)
    })
}

pub(crate) struct Destination {
    _directory: File,
    parent: PathBuf,
    name: Vec<u16>,
}

impl Destination {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let leaf = path
            .file_name()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        let name: Vec<_> = leaf.encode_wide().collect();
        if is_stage(path)
            || name.iter().any(|&code| matches!(code, 0 | 58))
            || name.last().is_some_and(|&code| matches!(code, 32 | 46))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid snapshot name",
            ));
        }
        let parent = path
            .parent()
            .filter(|part| !part.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let directory = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(parent)?;
        let metadata = directory.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid snapshot directory",
            ));
        }
        let parent = parent.canonicalize()?;
        let final_path = parent.join(leaf);
        match final_path.symlink_metadata() {
            Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(Self {
            _directory: directory,
            parent,
            name: final_path.as_os_str().encode_wide().collect(),
        })
    }

    pub(crate) fn available(&self) -> io::Result<u64> {
        let path: Vec<_> = self
            .parent
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut available = 0;
        // Get the current caller's quota-aware availability for this volume.
        let result =
            unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, null_mut(), null_mut()) };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(available)
    }

    pub(crate) fn stage(&self) -> io::Result<Stage> {
        let (file, name) = crate::stage_slot::claim(std::process::id(), |name| {
            OpenOptions::new()
                .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
                .create_new(true)
                .write(true)
                .share_mode(FILE_SHARE_READ)
                .open(self.parent.join(name))
        })?;
        Ok(Stage {
            file,
            name,
            published: false,
        })
    }

    pub(crate) fn publish(&self, mut stage: Stage) -> io::Result<()> {
        let name_bytes = self.name.len() * size_of::<u16>();
        let size = (offset_of!(FILE_RENAME_INFO, FileName) + name_bytes + size_of::<u16>())
            .max(size_of::<FILE_RENAME_INFO>());
        let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
        let rename = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        // Zeroed, aligned storage leaves ReplaceIfExists false and the name
        // NUL terminated. Both handles stay live until the native rename returns.
        let result = unsafe {
            (*rename).FileNameLength = name_bytes as u32;
            copy_nonoverlapping(
                self.name.as_ptr(),
                std::ptr::addr_of_mut!((*rename).FileName).cast(),
                self.name.len(),
            );
            SetFileInformationByHandle(
                stage.file.as_raw_handle(),
                FileRenameInfo,
                rename.cast(),
                size as u32,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        stage.published = true;
        Ok(())
    }
}

pub(crate) struct Stage {
    pub(crate) file: File,
    name: String,
    published: bool,
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        let delete = FILE_DISPOSITION_INFO { DeleteFile: true };
        // Delete the exact staged object through its owning handle.
        let result = unsafe {
            SetFileInformationByHandle(
                self.file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::addr_of!(delete).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        if result == 0 {
            eprintln!(
                "Staged snapshot retained ({}): {}",
                self.name,
                io::Error::last_os_error()
            );
        }
    }
}
