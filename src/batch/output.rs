//! Batch publishes only complete images. NTFS cleanup is tied to the
//! lifetime of the writer, including forced exit immediately after linking.
use crate::local_files::{index_name, open, Directory, StagedFile};
use std::{
    fs::File,
    io,
    mem::size_of,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
};
use windows::{
    Wdk::Storage::FileSystem::{FileLinkInformation, NtSetInformationFile, FILE_LINK_INFORMATION},
    Win32::{
        Foundation::{RtlNtStatusToDosError, HANDLE},
        System::IO::IO_STATUS_BLOCK,
    },
};

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidInput)
}

// Renaming a delete-on-close file would delete the finished output.
// Keep that handle out of the ordinary rename path entirely.
enum Pending {
    Link { file: File, path: PathBuf },
    Rename(StagedFile),
}

pub(super) struct OutputStage<'a> {
    directory: &'a Directory,
    pending: Pending,
}

impl<'a> OutputStage<'a> {
    pub(super) fn create(directory: &'a Directory, name: &str) -> io::Result<Self> {
        if !index_name(name) {
            return Err(invalid());
        }
        let path = directory.path.join(name);
        let pending = if directory.is_ntfs()? {
            Pending::Link {
                file: StagedFile::temporary(&path)?,
                path,
            }
        } else {
            Pending::Rename(StagedFile::create(path)?)
        };
        Ok(Self { directory, pending })
    }

    pub(super) fn writer(&self) -> &File {
        match &self.pending {
            Pending::Link { file, .. } => file,
            Pending::Rename(stage) => &stage.file,
        }
    }

    pub(super) fn path(&self) -> &Path {
        match &self.pending {
            Pending::Link { path, .. } => path,
            Pending::Rename(stage) => &stage.path,
        }
    }

    fn commit(&mut self, output: &Path) -> io::Result<()> {
        let leaf = output
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| index_name(s))
            .ok_or_else(invalid)?;
        if self.directory.path.join(leaf) != output {
            return Err(invalid());
        }
        match &mut self.pending {
            Pending::Link { file, .. } => link_new(file, self.directory.index_handle()?, leaf),
            Pending::Rename(stage) => stage.publish(output),
        }
    }

    /// Only a pre-commit failure returns Err. Once a name exists the caller
    /// must treat any missing or mismatched readback as an uncertain result.
    pub(super) fn publish(mut self, output: &Path) -> io::Result<Option<File>> {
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
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    const CHILD: &str = "REFLEXCORE_BATCH_STAGE_TEST";
    const TEMP: &str = "stage.partial";
    const RESULT: &str = "result.png";
    const DATA: &[u8] = b"sealed bytes";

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
            let root = std::env::temp_dir()
                .join(format!("reflex-output-{}", crate::task_integrity::run_id()));
            fs::create_dir(&root)?;
            let ready = root.join("ready");
            let neighbor = root.join("other.partial");
            fs::write(&neighbor, b"unrelated")?;
            let mut child = Command::new(std::env::current_exe()?)
                .args(["--exact", "batch::output::tests::writer_child"])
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
                assert!(crate::local_files::ordinary_single_link(&File::open(&result)?)?);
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
        let root =
            std::env::temp_dir().join(format!("reflex-output-{}", crate::task_integrity::run_id()));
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
