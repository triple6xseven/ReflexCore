//! Single-use publication for a freshly encoded Batch result. A writer may
//! disappear without running Rust destructors. NTFS closes the temporary name
//! on its behalf, including in the interval after the final link is created.
use super::{index_name, invalid, open, Directory, StagedFile};
use std::{fs::File, io, mem::size_of, os::windows::io::AsRawHandle, path::Path};
use windows::{
    Wdk::Storage::FileSystem::{FileLinkInformation, NtSetInformationFile, FILE_LINK_INFORMATION},
    Win32::{
        Foundation::{RtlNtStatusToDosError, HANDLE},
        Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE,
        System::IO::IO_STATUS_BLOCK,
    },
};

pub(crate) struct OutputStage<'a> {
    directory: &'a Directory,
    inner: StagedFile,
    delete_on_close: bool,
}

impl<'a> OutputStage<'a> {
    pub(crate) fn create(directory: &'a Directory, name: &str) -> io::Result<Self> {
        if !index_name(name) {
            return Err(invalid());
        }
        let delete_on_close = directory.is_ntfs()?;
        let flags = if delete_on_close {
            FILE_FLAG_DELETE_ON_CLOSE.0
        } else {
            0
        };
        let inner = StagedFile::with_flags(directory.path.join(name), flags)?;
        Ok(Self {
            directory,
            inner,
            delete_on_close,
        })
    }

    pub(crate) fn writer(&self) -> &File {
        &self.inner.file
    }

    pub(crate) fn path(&self) -> &Path {
        &self.inner.path
    }

    fn commit(&mut self, output: &Path) -> io::Result<()> {
        let leaf = output
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| index_name(s))
            .ok_or_else(invalid)?;
        if self.directory.path.join(leaf) != output || self.inner.published {
            return Err(invalid());
        }
        if !self.delete_on_close {
            return self.inner.publish(output);
        }
        // Renaming a delete-on-close file would delete the finished output.
        // Add one previously absent name to the exact open object instead.
        link_new(&self.inner.file, self.directory.index_handle()?, leaf)?;
        self.inner.published = true;
        Ok(())
    }

    /// Only a pre-commit failure returns Err. Once a name exists the caller
    /// must treat any missing or mismatched readback as an uncertain result.
    pub(crate) fn publish(mut self, output: &Path) -> io::Result<Option<File>> {
        self.commit(output)?;
        // Keep the object alive across writer close to prevent ID reuse.
        // The temporary link must be gone before the single-link check.
        let hold = open(output, true, 7).ok();
        drop(self);
        Ok(hold.and_then(|_pin| open(output, true, 1).ok()))
    }
}

fn link_new(file: &File, parent: &File, leaf: &str) -> io::Result<()> {
    let name: Vec<_> = leaf.encode_utf16().collect();
    if name.len() > 255 {
        return Err(invalid());
    }
    let bytes = name.len() * size_of::<u16>();
    let size = size_of::<FILE_LINK_INFORMATION>() + bytes;
    let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
    let link = storage.as_mut_ptr().cast::<FILE_LINK_INFORMATION>();
    let mut io_status = IO_STATUS_BLOCK::default();
    // Word-aligned zeroed storage leaves ReplaceIfExists false. The flexible
    // UTF-16 tail and both handles outlive this synchronous call.
    let status = unsafe {
        (*link).RootDirectory = HANDLE(parent.as_raw_handle());
        (*link).FileNameLength = bytes as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*link).FileName).cast::<u16>(),
            name.len(),
        );
        NtSetInformationFile(
            HANDLE(file.as_raw_handle()),
            &mut io_status,
            link.cast(),
            size as u32,
            FileLinkInformation,
        )
    };
    if status.0 < 0 {
        return Err(io::Error::from_raw_os_error(
            unsafe { RtlNtStatusToDosError(status) } as i32,
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        os::windows::fs::MetadataExt,
        path::PathBuf,
        process::{Command, Stdio},
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    const CHILD: &str = "REFLEXCORE_BATCH_STAGE_TEST";
    const TEMP: &str = "stage.partial";
    const RESULT: &str = "result.png";
    const DATA: &[u8] = b"sealed bytes";
    static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

    // Both crates run these fixtures without depending on the app's modules.
    fn fixture_root() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let pid = std::process::id();
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("reflex-output-{stamp:032x}{pid:08x}{sequence:016x}"))
    }

    fn ordinary_single_link(file: &File) -> io::Result<bool> {
        use ::windows::Win32::Storage::FileSystem::{
            FileStandardInfo, GetFileInformationByHandleEx, FILE_STANDARD_INFO,
        };
        const UNSAFE_ATTRIBUTES: u32 = 0x400 | 0x1000 | 0x40000 | 0x400000;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
            return Ok(false);
        }
        let mut info = FILE_STANDARD_INFO::default();
        unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileStandardInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<FILE_STANDARD_INFO>() as u32,
            )
        }
        .map_err(io::Error::from)?;
        Ok(info.NumberOfLinks == 1)
    }

    #[test]
    fn writer_child() -> io::Result<()> {
        let Ok(mode) = std::env::var(CHILD) else {
            return Ok(());
        };
        let root = std::env::current_dir()?;
        assert!(root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("reflex-output-"));
        let directory = Directory::owned_parent(&root)?;
        directory.require_ntfs()?;
        let mut stage = OutputStage::create(&directory, TEMP)?;
        stage.writer().write_all(DATA)?;
        stage.writer().sync_all()?;
        if mode == "linked" {
            stage.commit(&root.join(RESULT))?;
        }
        // Keep the exclusive writer alive until the parent terminates this process.
        File::create_new(root.join("ready"))?;
        let _ = io::stdin().read(&mut [0u8])?;
        panic!("child must be terminated with its writer open")
    }

    #[test]
    fn hard_exit_removes_only_the_staging_name() -> io::Result<()> {
        for mode in ["pending", "linked"] {
            let root = fixture_root();
            fs::create_dir(&root)?;
            let ready = root.join("ready");
            let neighbor = root.join("other.partial");
            fs::write(&neighbor, b"unrelated")?;
            let mut child = Command::new(std::env::current_exe()?)
                .args(["--exact", "local_files::output::tests::writer_child"])
                .current_dir(&root)
                .env(CHILD, mode)
                .stdin(Stdio::piped())
                .spawn()?;
            let start = Instant::now();
            while !ready.exists() && start.elapsed() < Duration::from_secs(15) {
                if child.try_wait()?.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let staged = root.join(TEMP).exists();
            child.kill()?;
            let outcome = child.wait()?;
            assert!(
                ready.exists() && staged && !outcome.success(),
                "writer did not reach {mode}"
            );
            assert!(!root.join(TEMP).try_exists()?);
            assert_eq!(fs::read(&neighbor)?, b"unrelated");
            let result = root.join(RESULT);
            if mode == "linked" {
                assert_eq!(fs::read(&result)?, DATA);
                assert!(ordinary_single_link(&File::open(&result)?)?);
                fs::remove_file(result)?;
            } else {
                assert!(!result.try_exists()?);
            }
            fs::remove_file(neighbor)?;
            fs::remove_file(ready)?;
            fs::remove_dir(root)?;
        }
        Ok(())
    }

    #[test]
    fn late_collision_does_not_replace_the_winner() -> io::Result<()> {
        let root = fixture_root();
        fs::create_dir(&root)?;
        let directory = Directory::owned_parent(&root)?;
        let stage = OutputStage::create(&directory, TEMP)?;
        stage.writer().write_all(DATA)?;
        let result = root.join(RESULT);
        fs::write(&result, b"winner")?;
        assert!(stage.publish(&result).is_err());
        assert_eq!(fs::read(&result)?, b"winner");
        assert!(!root.join(TEMP).try_exists()?);
        fs::remove_file(result)?;
        drop(directory);
        fs::remove_dir(root)
    }
}
