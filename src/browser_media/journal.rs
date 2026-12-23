//! Windows current-user journal and optional subject cache. Only fixed,
//! application-owned records can be replaced. Images use no-replace handles.
use super::*;
use std::fs::{self, OpenOptions, TryLockError};
use std::os::windows::fs::OpenOptionsExt;

pub(super) const ERROR: &str =
    "Media history unavailable. Check your Windows profile and free space.";
const LIMIT: usize = 1024 * 1024;

fn protect(input: &[u8], encrypt: bool) -> Checked<Vec<u8>> {
    crate::local_dpapi::protect(input, encrypt, None, LIMIT).ok_or(ERROR)
}

/// Only Commit serializes and replaces queue.bin. Keep is useful when the
/// decision depends on state observed under the same queue lease.
pub(super) enum Edit<T> {
    Keep(T),
    Commit(T),
}

impl<T> Edit<T> {
    pub fn when(dirty: bool, result: T) -> Self {
        if dirty {
            Self::Commit(result)
        } else {
            Self::Keep(result)
        }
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

    pub fn read<T>(&self, action: impl FnOnce(&Queue) -> Checked<T>) -> Checked<T> {
        self.edit(|queue| action(queue).map(Edit::Keep))
    }

    pub fn write<T>(&self, action: impl FnOnce(&mut Queue) -> Checked<T>) -> Checked<T> {
        self.edit(|queue| action(queue).map(Edit::Commit))
    }

    pub fn edit<T>(&self, action: impl FnOnce(&mut Queue) -> Checked<Edit<T>>) -> Checked<T> {
        self.transaction(Duration::from_secs(3), action)
    }

    // The subjects.lock owner alone reads and commits this disposable DPAPI
    // cache. Keep it separate so a previous Studio can always read the queue.
    pub fn subject_cache<T: serde::de::DeserializeOwned>(&self) -> Checked<Option<T>> {
        let path = self.0.path.join("subject-cache.bin");
        let pin = match scope::open(&path, false, 1) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            other => other.map_err(|_| ERROR)?,
        };
        let info = pin.metadata().map_err(|_| ERROR)?;
        if !info.is_file()
            || info.len() > LIMIT as u64
            || info.file_attributes() & UNSAFE_ATTRIBUTES != 0
        {
            return Err(ERROR);
        }
        let sealed = fs::read(path).map_err(|_| ERROR)?;
        serde_json::from_slice(&protect(&sealed, false)?)
            .map(Some)
            .map_err(|_| ERROR)
    }

    pub fn save_subject_cache(
        &self,
        cache: &impl Serialize,
        replacing: bool,
        owner: Option<&watch::Receiver<()>>,
    ) -> Checked<()> {
        let bytes = protect(&serde_json::to_vec(cache).map_err(|_| ERROR)?, true)?;
        if let Some(stop) = owner {
            active(stop)?;
        }
        let temp = self
            .0
            .path
            .join(format!("pending-subjects-{}.bin", task_integrity::run_id()));
        let mut stage = scope::StagedFile::create(temp).map_err(|_| ERROR)?;
        stage.file.write_all(&bytes).map_err(|_| ERROR)?;
        stage.file.sync_all().map_err(|_| ERROR)?;
        // The owner signals through this watch channel. Order the last
        // check and atomic rename against that signal. Never hold a loan
        // over serialization, encryption, flushing or model work.
        let _publication = owner.map(watch::Receiver::borrow);
        if let Some(stop) = owner {
            active(stop)?;
        }
        stage.commit_subject_cache(replacing).map_err(|_| ERROR)
    }

    // Let a concurrent status read finish, but skip optional feedback
    // rather than blocking a transfer for the normal three-second timeout.
    pub fn try_update(&self, action: impl FnOnce(&mut Queue) -> Checked<()>) -> Checked<()> {
        self.transaction(Duration::from_millis(60), |q| action(q).map(Edit::Commit))
    }

    fn transaction<T>(
        &self,
        timeout: Duration,
        action: impl FnOnce(&mut Queue) -> Checked<Edit<T>>,
    ) -> Checked<T> {
        let started = std::time::Instant::now();
        let _guard = loop {
            if let Some(lock) = self.claim("journal.lock")? {
                break lock;
            }
            if started.elapsed() >= timeout {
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
        let result = match action(&mut state)? {
            Edit::Keep(value) => return Ok(value),
            Edit::Commit(value) => value,
        };
        {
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
