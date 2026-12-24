//! Serialized cross-process commits. A new complete, flushed generation is
//! published without replacement before its authenticated predecessor retires.
//! A crash between those steps leaves two adjacent generations. Pending files
//! are never read as committed state.
use super::*;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO},
};

const STORE: &str = "reflexcore.shelf.inventory.v1";
const SIZE: usize = 4 * 1024 * 1024;
const OWNERS: usize = 64;
const TOTAL: usize = 1024;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

fn private<T>(r: io::Result<T>) -> Checked<T> {
    r.map_err(|_| UNAVAILABLE)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    expires: u64,
    count: usize,
    sealed: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Inventory {
    generation: u64,
    updated: u64,
    owners: BTreeMap<String, Slot>,
}

fn key(secret: &str) -> String {
    format!("{:x}", Sha256::digest(format!("{STORE}:owner:{secret}")))
}

fn valid_view(view: &View, expires: u64, count: usize) -> bool {
    view.revision > 0
        && view.collections.len() <= COLLECTIONS
        && view
            .collections
            .iter()
            .map(|c| c.items.len())
            .sum::<usize>()
            == count
        && view.collections.iter().all(|c| {
            validate_id(&c.id).is_ok()
                && valid_name(&c.name)
                && c.expires <= expires
                && c.items.len() <= ITEMS
                && c.items.iter().all(|item| {
                    let r = &item.receipt;
                    validate_id(&item.id).is_ok()
                        && file_name(&r.output).is_ok()
                        && (r.schema == FILE_SCHEMA && r.stamp.bytes <= MAX_FILE
                            || r.schema == SCHEMA
                                && r.output.extension().is_some_and(|s| s == "png")
                                && (1..=MAX_OUTPUT).contains(&r.stamp.bytes))
                        && r.observed > 0
                        && r.observed < r.expires
                        && r.expires - r.observed <= LIFETIME_MS
                        && r.expires <= c.expires
                        && r.sha256.len() == 64
                        && lower_hex(&r.sha256)
                })
        })
}

impl Inventory {
    pub(super) fn prune(&mut self, time: u64) -> bool {
        let n = self.owners.len();
        self.owners.retain(|_, s| s.expires > time);
        n != self.owners.len()
    }

    fn bounded(&self) -> bool {
        self.owners.len() <= OWNERS
            && self.owners.values().all(|s| s.count <= COLLECTIONS * ITEMS)
            && self.owners.values().map(|s| s.count).sum::<usize>() <= TOTAL
    }

    // The global envelope can enforce quotas and expire abandoned scopes.
    // It contains neither owner keys nor plaintext names or references.
    pub(super) fn read(&self, secret: &str) -> Checked<View> {
        let Some(slot) = self.owners.get(&key(secret)) else {
            return Ok(View::default());
        };
        let sealed = &slot.sealed;
        let bytes = (0..sealed.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&sealed[i..i + 2], 16).map_err(|_| UNAVAILABLE))
            .collect::<Checked<Vec<_>>>()?;
        let entropy = format!("{STORE}:view:{secret}");
        let plain = local_dpapi::protect(&bytes, false, Some(entropy.as_bytes()), SIZE)
            .ok_or(UNAVAILABLE)?;
        let view = serde_json::from_slice(&plain).map_err(|_| UNAVAILABLE)?;
        if !valid_view(&view, slot.expires, slot.count) {
            return Err(UNAVAILABLE);
        }
        Ok(view)
    }

    pub(super) fn write(
        &mut self,
        secret: &str,
        view: &mut View,
        time: u64,
        mutation: bool,
    ) -> Checked<()> {
        use std::fmt::Write as _;
        let tag = key(secret);
        view.revision = view.revision.checked_add(1).ok_or(LIMIT)?;
        let expires = if mutation {
            time.checked_add(LIFETIME_MS).ok_or(UNAVAILABLE)?
        } else {
            self.owners.get(&tag).ok_or(UNAVAILABLE)?.expires
        };
        let count = view.collections.iter().map(|c| c.items.len()).sum();
        if !valid_view(view, expires, count) {
            return Err(UNAVAILABLE);
        }
        let plain = serde_json::to_vec(view).map_err(|_| UNAVAILABLE)?;
        let entropy = format!("{STORE}:view:{secret}");
        let bytes = local_dpapi::protect(&plain, true, Some(entropy.as_bytes()), SIZE)
            .ok_or(UNAVAILABLE)?;
        let mut sealed = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            write!(sealed, "{b:02x}").map_err(|_| UNAVAILABLE)?;
        }
        self.owners.insert(
            tag,
            Slot {
                count,
                expires,
                sealed,
            },
        );
        if !self.bounded() {
            return Err(LIMIT);
        }
        Ok(())
    }
}

fn directory(home: &Path) -> Checked<local::Directory> {
    let mut folder = private(files::batch_folder(home))?;
    private(folder.require_ntfs())?;
    for name in ["ReflexCore", "Shelf"] {
        let next = folder.path.join(name);
        match fs::create_dir(&next) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(_) => return Err(UNAVAILABLE),
        }
        folder = private(files::batch_folder(&next))?;
    }
    Ok(folder)
}

fn lock(dir: &local::Directory, name: &str, wait: Duration) -> Checked<File> {
    let path = dir.path.join(name);
    let start = Instant::now();
    loop {
        // A nonshared handle releases automatically on process death.
        let result = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(&path);
        match result {
            Ok(f) => {
                if !private(local::ordinary_single_link(&f))? || private(f.metadata())?.len() != 0 {
                    return Err(UNAVAILABLE);
                }
                return Ok(f);
            }
            Err(e) if e.raw_os_error() == Some(32) => {
                if start.elapsed() >= wait {
                    return Err("busy");
                }
                std::thread::sleep(Duration::from_millis(12));
            }
            Err(_) => return Err(UNAVAILABLE),
        }
    }
}

/// Bound expensive observations across independent native children, without
/// monopolizing the short inventory commit lock. A lost child releases the
/// handle automatically. Acquire before the inventory lock and never wait
/// for another observer while holding the commit lease.
pub(super) fn observation_lease(home: &Path) -> Checked<(local::Directory, File)> {
    let dir = directory(home)?;
    let lease = lock(&dir, "inventory-observe.lock", Duration::ZERO)?;
    Ok((dir, lease))
}

fn disposition(file: &File, remove: bool) -> Checked<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: remove };
    // The handle names either our CREATE_NEW stage or a validated generation
    // held without write or delete sharing from its read through retirement.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    }
    .map_err(|_| UNAVAILABLE)
}

fn entropy(dir: &local::Directory, file: &File) -> Checked<String> {
    let parent = private(dir.index_handle().and_then(local::object_identity))?.parts();
    let id = ordinary(file).map_err(|_| UNAVAILABLE)?.parts();
    Ok(format!("{STORE}:{parent:?}:{id:?}"))
}

fn read(dir: &local::Directory, path: &Path) -> Checked<Option<(Inventory, File)>> {
    let pin = match local::open(path, false, 5) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(UNAVAILABLE),
    };
    let length = private(pin.metadata())?.len();
    if !(33..=SIZE as u64).contains(&length) {
        return Err(UNAVAILABLE);
    }
    let extra = entropy(dir, &pin)?;
    let mut file = private(
        OpenOptions::new()
            .read(true)
            .access_mode(0x8001_0000) // GENERIC_READ | DELETE
            .share_mode(1)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path),
    )?;
    if extra != entropy(dir, &file)? {
        return Err(UNAVAILABLE);
    }
    let mut bytes = Vec::new();
    private(
        Read::by_ref(&mut file)
            .take(length + 1)
            .read_to_end(&mut bytes),
    )?;
    if bytes.len() as u64 != length || bytes[..32] != Sha256::digest(&bytes[32..])[..] {
        return Err(UNAVAILABLE);
    }
    let raw = local_dpapi::protect(&bytes[32..], false, Some(extra.as_bytes()), SIZE)
        .ok_or(UNAVAILABLE)?;
    let state: Inventory = serde_json::from_slice(&raw).map_err(|_| UNAVAILABLE)?;
    if state.generation == 0
        || state.updated == 0
        || state.updated > now().ok_or(UNAVAILABLE)?
        || !state.bounded()
        || state.owners.iter().any(|(tag, s)| {
            tag.len() != 64
                || !lower_hex(tag)
                || s.sealed.is_empty()
                || s.sealed.len() % 2 != 0
                || !lower_hex(&s.sealed)
                || s.expires <= state.updated
                || s.expires - state.updated > LIFETIME_MS
        })
    {
        return Err(UNAVAILABLE);
    }
    Ok(Some((state, file)))
}

pub(super) struct Journal {
    dir: local::Directory,
    _lock: File,
    head: Option<File>,
}

impl Journal {
    pub(super) fn open(home: &Path) -> Checked<(Self, Inventory)> {
        let dir = directory(home)?;
        let guard = lock(&dir, "inventory.lock", Duration::from_secs(2))?;
        let mut generations = Vec::new();
        for n in 0..2 {
            if let Some((state, file)) = read(&dir, &dir.path.join(format!("inventory-{n}.bin")))? {
                if state.generation % 2 != n {
                    return Err(UNAVAILABLE);
                }
                generations.push((state, file));
            }
        }
        generations.sort_by_key(|(state, _)| state.generation);
        let (state, head) = if let Some((state, latest)) = generations.pop() {
            if let Some((previous, old)) = generations.pop() {
                if previous.generation + 1 != state.generation || previous.updated > state.updated {
                    return Err(UNAVAILABLE);
                }
                disposition(&old, true)?;
            }
            (state, Some(latest))
        } else {
            (Inventory::default(), None)
        };
        Ok((
            Self {
                dir,
                _lock: guard,
                head,
            },
            state,
        ))
    }

    fn stage(&self, generation: u64) -> Checked<local::StagedFile> {
        // Accommodate a crash just before the delete disposition was set.
        // Leave incomplete or foreign files untouched, with a fixed slot cap.
        for n in 0..3 {
            let path = self.dir.path.join(format!(".pending-{n}.bin"));
            match read(&self.dir, &path) {
                Ok(None) => (),
                Ok(Some((state, file))) if state.generation == generation => {
                    disposition(&file, true)?
                }
                _ => continue,
            }
            if let Ok(stage) = local::StagedFile::create(path) {
                return Ok(stage);
            }
        }
        Err(UNAVAILABLE)
    }

    pub(super) fn commit(&mut self, data: &mut Inventory, time: u64, deadline: u64) -> Checked<()> {
        data.generation = data.generation.checked_add(1).ok_or(LIMIT)?;
        data.updated = time;
        let destination = self
            .dir
            .path
            .join(format!("inventory-{}.bin", data.generation % 2));
        let raw = serde_json::to_vec(data).map_err(|_| UNAVAILABLE)?;
        if raw.len() > SIZE - 1024 {
            return Err(LIMIT);
        }
        let mut stage = self.stage(data.generation)?;
        let extra = entropy(&self.dir, &stage.file)?;
        disposition(&stage.file, true)?;
        let payload = local_dpapi::protect(&raw, true, Some(extra.as_bytes()), SIZE - 32)
            .ok_or(UNAVAILABLE)?;
        let mut bytes = Sha256::digest(&payload).to_vec();
        bytes.extend_from_slice(&payload);
        private(stage.file.write_all(&bytes))?;
        private(stage.file.sync_all())?;
        private(stage.file.rewind())?;
        let mut check = Vec::new();
        private(
            Read::by_ref(&mut stage.file)
                .take(bytes.len() as u64 + 1)
                .read_to_end(&mut check),
        )?;
        if bytes != check || !(time..deadline).contains(&now().ok_or(UNAVAILABLE)?) {
            return Err(UNAVAILABLE);
        }
        disposition(&stage.file, false)?;
        private(stage.publish(&destination))?;
        // Never fail a committed request on cleanup. Opening the next session
        // recognizes and retires an interrupted predecessor by generation.
        if let Some(old) = self.head.take() {
            let _ = disposition(&old, true);
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn restart_selects_only_complete_publications() {
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let dir = self.0.join("ReflexCore/Shelf");
            for name in ["inventory.lock", "inventory-0.bin", "inventory-1.bin"] {
                let _ = fs::remove_file(dir.join(name));
            }
            let _ = fs::remove_dir(&dir);
            let _ = fs::remove_dir(self.0.join("ReflexCore"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    let root = std::env::temp_dir().join(format!("rc-shelf-{}", task_integrity::run_id()));
    eprintln!("Shelf recovery fixture: {}", root.display());
    fs::create_dir(&root).unwrap();
    let _scratch = Scratch(root.clone());
    let secret = "fb".repeat(32);
    let time = now().unwrap();
    let (mut journal, mut data) = Journal::open(&root).unwrap();
    let mut view = View::default();
    view.create("First", time).unwrap();
    data.write(&secret, &mut view, time, true).unwrap();
    journal.commit(&mut data, time, u64::MAX).unwrap();
    drop(journal);
    let dir = root.join("ReflexCore/Shelf");
    let first = fs::read(dir.join("inventory-1.bin")).unwrap();

    // Fail the last deadline check after staging and flushing.
    let (mut journal, mut data) = Journal::open(&root).unwrap();
    view.create("Second", time).unwrap();
    data.write(&secret, &mut view, time, true).unwrap();
    assert_eq!(journal.commit(&mut data, time, time), Err(UNAVAILABLE));
    drop(journal);
    assert_eq!(first, fs::read(dir.join("inventory-1.bin")).unwrap());
    assert!(!dir.join(".pending-0.bin").exists());
    assert!(!dir.join("inventory-0.bin").exists());

    // Model process exit after atomic publication but before predecessor cleanup.
    let (mut journal, mut data) = Journal::open(&root).unwrap();
    assert_eq!(data.read(&secret).unwrap().revision, 1);
    let previous = journal.head.take().unwrap();
    let mut view = data.read(&secret).unwrap();
    view.create("Second", time).unwrap();
    data.write(&secret, &mut view, time, true).unwrap();
    journal.commit(&mut data, time, u64::MAX).unwrap();
    drop(previous);
    drop(journal);
    assert!(dir.join("inventory-1.bin").exists() && dir.join("inventory-0.bin").exists());
    let (_journal, data) = Journal::open(&root).unwrap();
    assert_eq!(data.read(&secret).unwrap().revision, 2);
    assert!(!dir.join("inventory-1.bin").exists());
}
