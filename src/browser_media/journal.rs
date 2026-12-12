//! Windows current-user journal. Only this small application-owned file can
//! be replaced. The image writer always uses a separate no-replace handle.
use super::*;
use std::fs::{self, OpenOptions, TryLockError};
use std::os::windows::fs::OpenOptionsExt;
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};

pub(super) const ERROR: &str =
    "Media history unavailable. Check your Windows profile and free space.";
const LIMIT: usize = 1024 * 1024;

fn protect(input: &[u8], encrypt: bool) -> Checked<Vec<u8>> {
    if input.is_empty() || input.len() > LIMIT {
        return Err(ERROR);
    }
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut result = CRYPT_INTEGER_BLOB::default();
    // DPAPI reads the borrowed input synchronously. Its output belongs to
    // LocalAlloc. Never display a prompt from a background worker.
    unsafe {
        if encrypt {
            CryptProtectData(
                &data,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        } else {
            CryptUnprotectData(
                &data,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        }
        .map_err(|_| ERROR)?;
        if result.pbData.is_null() {
            return Err(ERROR);
        }
        let length = result.cbData as usize;
        let bytes = (length > 0 && length <= LIMIT)
            .then(|| std::slice::from_raw_parts(result.pbData, length).to_vec());
        let _ = LocalFree(Some(HLOCAL(result.pbData.cast())));
        bytes.ok_or(ERROR)
    }
}

pub(super) struct Journal(scope::Directory);

impl Journal {
    pub fn open() -> Checked<Self> {
        let home = std::env::var_os("LOCALAPPDATA").ok_or(ERROR)?;
        Self::at(Path::new(&home))
    }

    pub fn at(home: &Path) -> Checked<Self> {
        let mut dir = scope::Directory::owned_parent(home).map_err(|_| ERROR)?;
        for name in ["ReflexCore", "MediaHunter"] {
            dir.check_index_path(UNSAFE_ATTRIBUTES).map_err(|_| ERROR)?;
            let child = dir.path.join(name);
            match fs::create_dir(&child) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err(ERROR),
            }
            dir = scope::Directory::owned_parent(&child).map_err(|_| ERROR)?;
        }
        dir.check_index_path(UNSAFE_ATTRIBUTES).map_err(|_| ERROR)?;
        Ok(Self(dir))
    }

    // Lock ownership ends even on forced process exit. Never use a PID or
    // the mere existence of a lock file to decide a job was abandoned.
    pub fn claim(&self, name: &str) -> Checked<Option<File>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(3)
            .custom_flags(0x0020_0000)
            .open(self.0.path.join(name))
            .map_err(|_| ERROR)?;
        let info = file.metadata().map_err(|_| ERROR)?;
        if !info.is_file() || info.file_attributes() & UNSAFE_ATTRIBUTES != 0 || info.len() != 0 {
            return Err(ERROR);
        }
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(_) => Err(ERROR),
        }
    }

    pub fn with<T>(
        &self,
        change: bool,
        action: impl FnOnce(&mut Queue) -> Checked<T>,
    ) -> Checked<T> {
        let started = std::time::Instant::now();
        let _guard = loop {
            if let Some(lock) = self.claim("journal.lock")? {
                break lock;
            }
            if started.elapsed() > Duration::from_secs(3) {
                return Err("Media history is busy. Refresh in a moment.");
            }
            std::thread::sleep(Duration::from_millis(12));
        };
        let path = self.0.path.join("queue.bin");
        let mut state = match scope::open(&path, false, 1) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Queue::default(),
            Err(_) => return Err(ERROR),
            Ok(pin) => {
                let info = pin.metadata().map_err(|_| ERROR)?;
                if !info.is_file()
                    || info.len() > LIMIT as u64
                    || info.file_attributes() & UNSAFE_ATTRIBUTES != 0
                {
                    return Err(ERROR);
                }
                let data = fs::read(&path).map_err(|_| ERROR)?;
                let state: Queue =
                    serde_json::from_slice(&protect(&data, false)?).map_err(|_| ERROR)?;
                if state.version != 1 || state.jobs.len() > MAX_JOBS {
                    return Err(ERROR);
                }
                state
            }
        };
        let result = action(&mut state)?;
        if change {
            let bytes = protect(&serde_json::to_vec(&state).map_err(|_| ERROR)?, true)?;
            let temp = self
                .0
                .path
                .join(format!("pending-{}.bin", task_integrity::run_id()));
            let mut stage = scope::StagedFile::create(temp).map_err(|_| ERROR)?;
            stage.file.write_all(&bytes).map_err(|_| ERROR)?;
            stage.file.sync_all().map_err(|_| ERROR)?;
            stage.commit_media_history().map_err(|_| ERROR)?;
        }
        Ok(result)
    }
}
