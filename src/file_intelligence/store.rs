use super::*;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const APPLICATION_ID: i64 = 0x52434649;
const SCHEMA_VERSION: i64 = 1;

fn resolve_parent(create: bool) -> Result<Option<local_files::Directory>> {
    let local = PathBuf::from(
        std::env::var_os("LOCALAPPDATA").ok_or("Local application data unavailable")?,
    );
    let mut parent = local_files::Directory::owned_parent(&local)?;
    parent.check_index_path(windows::UNSAFE_ATTRIBUTES)?;
    for segment in ["ReflexCore", "file-intelligence"] {
        let next = parent.path.join(segment);
        if create {
            match fs::create_dir(&next) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
        } else if let Err(error) = fs::symlink_metadata(&next) {
            if error.kind() == io::ErrorKind::NotFound {
                return Ok(None);
            }
            return Err(error.into());
        }
        let child = local_files::Directory::owned_parent(&next)?;
        child.check_index_path(windows::UNSAFE_ATTRIBUTES)?;
        parent = child;
    }
    let path = parent.path.join("index.sqlite3");
    if !create {
        if let Err(error) = fs::symlink_metadata(&path) {
            if error.kind() == io::ErrorKind::NotFound {
                return Ok(None);
            }
            return Err(error.into());
        }
    }
    // Transfer the validated, rename-protected directory into the connection
    // admission; do not drop and reopen the same ancestry.
    Ok(Some(parent))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Read,
    Update,
    Initialize,
}

// The connection drops before both identity pins. Only a selected scan
// may create the profile, create a file or initialize an empty database.
pub(super) struct Index {
    pub(super) db: Connection,
    pub(super) root: PathBuf,
    path: PathBuf,
    _database: File,
    _directory: local_files::Directory,
}

impl Index {
    pub(super) fn existing() -> Result<Option<Self>> {
        resolve_parent(false)?
            .map(|parent| open(parent, Access::Read))
            .transpose()
    }

    pub(super) fn required() -> Result<Self> {
        Self::existing()?.ok_or_else(|| "The selected index is unavailable.".into())
    }

    pub(super) fn for_scan() -> Result<Self> {
        let parent = resolve_parent(true)?.ok_or("Local file index directory unavailable")?;
        open(parent, Access::Initialize)
    }

    pub(super) fn for_update() -> Result<Option<Self>> {
        resolve_parent(false)?
            .map(|parent| open(parent, Access::Update))
            .transpose()
    }

    pub(super) fn into_writer(self) -> Result<Self> {
        // Delta checked the selection on this reader. Keep its file and
        // directory pinned while obtaining the new connection.
        let parent = local_files::Directory::owned_parent(
            self.path.parent().ok_or("Missing index directory")?,
        )?;
        let writer = open(parent, Access::Update);
        drop(self);
        writer
    }

    pub(super) fn bytes(&self) -> u64 {
        size(&self.path)
    }
}

fn open(parent: local_files::Directory, access: Access) -> Result<Index> {
    let path = parent.path.join("index.sqlite3");
    parent.check_index_path(windows::UNSAFE_ATTRIBUTES)?;
    let root = windows::canonical_scope(&parent)?;
    for name in [
        "index.sqlite3",
        "index.sqlite3-wal",
        "index.sqlite3-shm",
        "index.sqlite3-journal",
    ] {
        let checked = parent.path.join(name);
        match fs::symlink_metadata(&checked) {
            Ok(metadata) if metadata.is_file() => {
                let file = local_files::open(&checked, false, 7)?;
                let attrs = windows::observe_handle(name.into(), &file)?;
                if attrs.directory || !local_files::unique_link(&file)? {
                    return Err("File index requires private ordinary database files".into());
                }
            }
            Ok(_) => return Err("File index requires private ordinary database files".into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    // Pin the exact main file across SQLite open and writes. The directory
    // pin above protects the private namespace's ancestors.
    let pin_existing = || {
        OpenOptions::new()
            .read(true)
            .share_mode(3)
            .custom_flags(0x0020_0000)
            .open(&path)
    };
    let pin = if access != Access::Initialize {
        pin_existing()?
    } else {
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(3)
            .custom_flags(0x0020_0000)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => pin_existing()?,
            Err(error) => return Err(error.into()),
        }
    };
    if !local_files::unique_link(&pin)?
        || !pin.metadata()?.is_file()
        || pin.metadata()?.file_attributes() & windows::UNSAFE_ATTRIBUTES != 0
    {
        return Err("File index requires a private ordinary database file".into());
    }
    use rusqlite::OpenFlags;
    use std::os::windows::fs::MetadataExt;
    let flags = if access == Access::Read {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let mut db = Connection::open_with_flags(
        &path,
        flags | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;

    db.busy_timeout(Duration::from_millis(900))?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.pragma_update(None, "cache_size", -8192)?;
    db.pragma_update(None, "temp_store", 1)?;
    // Only initialization needs the pre-transaction header; every access
    // still validates the current header below before returning an Index.
    if access == Access::Initialize && header(&db)? == (0, 0) {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            let objects: i64 =
                tx.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
            if objects != 0 {
                return Err("Unrecognized database. Preserve it for recovery.".into());
            }
            tx.pragma_update(None, "auto_vacuum", 2)?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;
    }
    let (id, version) = header(&db)?;
    if (id, version) != (APPLICATION_ID, SCHEMA_VERSION) {
        return Err("Unsupported file-index schema. Preserve it for recovery.".into());
    }
    Ok(Index {
        db,
        root,
        path,
        _database: pin,
        _directory: parent,
    })
}

fn header(db: &Connection) -> Result<(i64, i64)> {
    Ok(db.query_row(
        "SELECT application_id,user_version FROM pragma_application_id(),pragma_user_version()",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

pub(super) fn enable_writer(db: &Connection) -> Result<()> {
    let journal: String = db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
    if journal != "wal" {
        return Err("File index requires reliable snapshot transactions".into());
    }
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "secure_delete", true)?;
    db.pragma_update(None, "max_page_count", 262_144)?;
    Ok(())
}

// Each File Intelligence operation owns the progress handler, a standard
// positive busy timeout, and its own transaction boundary. Never adopt an
// ambient transaction or overwrite an unknown/custom busy callback.
struct OperationScope<'a> {
    db: &'a mut Connection,
    timeout: Duration,
    active: bool,
}

impl OperationScope<'_> {
    fn cleanup(&mut self) -> Result<()> {
        // Mandatory cleanup must not run through either cancellation hook.
        // Attempt ALL steps even if restoring one hook returns an error.
        let progress = self.db.progress_handler(0, None::<fn() -> bool>);
        let busy = self.db.busy_timeout(self.timeout);
        let rollback = if self.db.is_autocommit() {
            Ok(())
        } else {
            self.db.execute_batch("ROLLBACK")
        };
        let mut problems: Vec<_> = [progress, busy, rollback]
            .into_iter()
            .filter_map(|result| result.err())
            .map(|error| error.to_string())
            .collect();
        if !self.db.is_autocommit() {
            problems.push("transaction still active".into());
        }
        if problems.is_empty() {
            self.active = false;
            Ok(())
        } else {
            // Keep the guard armed for one best-effort attempt on Drop.
            Err(format!(
                "File index operation cleanup failed; check the persisted state: {}",
                problems.join("; ")
            )
            .into())
        }
    }
}

impl Drop for OperationScope<'_> {
    fn drop(&mut self) {
        if self.active {
            let _ = self.cleanup();
        }
    }
}

#[derive(Debug)]
struct OperationCleanupError {
    primary: Box<dyn std::error::Error>,
    cleanup: Box<dyn std::error::Error>,
}

impl std::fmt::Display for OperationCleanupError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}; {}", self.primary, self.cleanup)
    }
}

impl std::error::Error for OperationCleanupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.primary.as_ref())
    }
}

// Both SQLite callbacks share the actual FnMut stop predicate; counters in
// callers remain ordered. Never hold the mutex while sleeping. Catch a
// predicate panic before the rusqlite trampoline can interpret it as false.
fn stop_requested<F: FnMut() -> bool>(stop: &Mutex<F>) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match stop.lock() {
        Ok(mut predicate) => predicate(),
        Err(_) => true,
    }))
    .unwrap_or(true)
}

pub(super) fn interruptible<T>(
    db: &mut Connection,
    stop: impl FnMut() -> bool + Send + 'static,
    operation: impl FnOnce(&mut Connection) -> Result<T>,
) -> Result<T> {
    if !db.is_autocommit() {
        return Err("File index operation cannot adopt an existing transaction".into());
    }
    let milliseconds: i64 = db.pragma_query_value(None, "busy_timeout", |row| row.get(0))?;
    if !(1..=i32::MAX as i64).contains(&milliseconds) {
        // SQLite reports zero for both an unknown custom busy handler and a
        // disabled timeout. Do not silently destroy either policy.
        return Err("File index operation requires its own positive busy timeout".into());
    }
    let timeout = Duration::from_millis(milliseconds as u64);
    let mut scope = OperationScope {
        db,
        timeout,
        active: true,
    };
    let stop = Arc::new(Mutex::new(stop));
    let vm_stop = Arc::clone(&stop);
    scope
        .db
        .progress_handler(1_000, Some(move || stop_requested(&vm_stop)))?;
    let mut wait_started = Instant::now();
    scope.db.busy_handler(Some(move |count: i32| {
        // One budget per lock encounter, not per entire request.
        if count == 0 {
            wait_started = Instant::now();
        }
        if stop_requested(&stop) {
            return false;
        }
        let remaining = timeout.saturating_sub(wait_started.elapsed());
        if remaining.is_zero() {
            return false;
        }
        // Bounded backoff; check Stop/deadline between short sleep slices.
        let delay = Duration::from_millis(1 << count.clamp(0, 5));
        let wake = Instant::now() + delay.min(remaining);
        loop {
            let rest = wake.saturating_duration_since(Instant::now());
            if rest.is_zero() {
                // Permit the final SQLite acquisition attempt after the
                // last sleep, even if the remaining budget is now zero.
                return !stop_requested(&stop);
            }
            std::thread::sleep(rest.min(Duration::from_millis(10)));
            if stop_requested(&stop) {
                return false;
            }
        }
    }))?;

    let result = operation(&mut *scope.db);
    let leaked = !scope.db.is_autocommit();
    let cleanup = scope.cleanup();
    match (result, cleanup) {
        // Preserve the actual error, including SQLITE_BUSY when SQLite's
        // busy callback declined another retry. Never manufacture INTERRUPT.
        (Err(primary), Ok(())) => Err(primary),
        (Err(primary), Err(cleanup)) => Err(OperationCleanupError { primary, cleanup }.into()),
        (Ok(_), Err(cleanup)) => Err(cleanup),
        (Ok(_), Ok(())) if leaked => {
            Err("File index operation left an uncommitted transaction; rolled back".into())
        }
        (Ok(value), Ok(())) => Ok(value),
    }
}

#[cfg(test)]
#[path = "store/lifecycle_tests.rs"]
mod lifecycle_tests;

pub(super) fn prepare_parent_search(db: &Connection) -> Result<()> {
    // Additive and rollback-compatible. Called inside a snapshot write,
    // never from a search, listing, pause, or scope removal.
    db.execute_batch(
        "CREATE INDEX IF NOT EXISTS entry_parent_extension ON entry(scope,parent,extension)",
    )?;
    Ok(())
}

pub(super) fn prepare_scope_maintenance(db: &Connection) -> Result<()> {
    // SQLite already stores the rowid (our id) in each of these indexes.
    // Reuse the old pages before allocating the parent lookup index.
    let (legacy_name, legacy_size): (bool, bool) = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_index_info('entry_name') WHERE seqno=2 AND name='id'),
                EXISTS(SELECT 1 FROM pragma_index_info('entry_size') WHERE seqno=2 AND name='id')",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if legacy_name {
        db.execute_batch("DROP INDEX entry_name; CREATE INDEX entry_name ON entry(scope,name_key)")?;
    }
    if legacy_size {
        db.execute_batch("DROP INDEX entry_size; CREATE INDEX entry_size ON entry(scope,size DESC)")?;
    }
    db.execute_batch("CREATE INDEX IF NOT EXISTS entry_directory_parent ON entry(parent)")?;
    Ok(())
}

pub(super) fn has_parent_search(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema
         WHERE type='index' AND name='entry_parent_extension')",
        [],
        |row| row.get(0),
    )?)
}

fn size(path: &Path) -> u64 {
    ["", "-wal", "-shm", "-journal"]
        .iter()
        .filter_map(|suffix| {
            let file = path.with_file_name(format!("index.sqlite3{suffix}"));
            let metadata = fs::symlink_metadata(file).ok()?;
            (metadata.is_file()).then_some(metadata.len())
        })
        .sum()
}

const SCHEMA: &str = "
CREATE TABLE scope(
  id INTEGER PRIMARY KEY AUTOINCREMENT, root TEXT NOT NULL UNIQUE,
  root_volume TEXT, root_file TEXT, generation INTEGER NOT NULL,
  files INTEGER NOT NULL, dirs INTEGER NOT NULL, skipped INTEGER NOT NULL,
  coverage TEXT NOT NULL CHECK(coverage IN ('complete','partial')),
  scanned_ms INTEGER NOT NULL, elapsed_ms INTEGER NOT NULL,
  logical INTEGER NOT NULL, previous_logical INTEGER
);
CREATE TABLE directory(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  relative TEXT NOT NULL, path_key TEXT NOT NULL,
  logical INTEGER NOT NULL DEFAULT 0, files INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX directory_scope ON directory(scope);
CREATE TABLE entry(
  id INTEGER PRIMARY KEY, scope INTEGER NOT NULL REFERENCES scope(id) ON DELETE CASCADE,
  parent INTEGER NOT NULL REFERENCES directory(id) ON DELETE CASCADE,
  name TEXT NOT NULL, name_key TEXT NOT NULL, extension TEXT NOT NULL,
  is_directory INTEGER NOT NULL, size INTEGER, created INTEGER, modified INTEGER,
  attributes INTEGER NOT NULL, file_id TEXT
);
CREATE INDEX entry_name ON entry(scope, name_key);
CREATE INDEX entry_size ON entry(scope, size DESC);
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_cancellation_interrupts_count_and_releases_snapshot() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch(SCHEMA)?;
        db.execute_batch(
            r"INSERT INTO scope(root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical)
             VALUES ('C:\Fixture',1,4096,1,0,'complete',0,0,4096);
             INSERT INTO directory(id,scope,relative,path_key) VALUES (1,1,'','C:\Fixture');
             WITH RECURSIVE numbers(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM numbers WHERE n<4096)
             INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes)
             SELECT 1,1,printf('Readme%04d.txt',n),printf('README%04d.TXT',n),'TXT',0,0 FROM numbers;",
        )?;
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let request = br#"{"scope":1,"generation":1,"name":"read"}"#;
        let result = search_with_cancellation(
            &mut db,
            decode(request)?,
            move || stopped.load(Ordering::Acquire),
            &mut |page| {
                assert_eq!(page["rows"][0]["name"], "Readme0001.txt");
                assert!(page.get("total").is_none());
                cancel.store(true, Ordering::Release);
                Ok(())
            },
        );
        assert!(matches!(
            result.err().and_then(|error| error.downcast::<rusqlite::Error>().ok()).as_deref(),
            Some(rusqlite::Error::SqliteFailure(error, _))
                if error.code == rusqlite::ErrorCode::OperationInterrupted
        ));
        assert!(db.is_autocommit());
        assert_eq!(search(&mut db, decode(request)?)?["total"], 4096);
        Ok(())
    }

    #[test]
    fn interrupted_scope_cascade_releases_transaction_and_preserves_index() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(SCHEMA)?;
        db.execute_batch(
            r"CREATE INDEX entry_parent_extension ON entry(scope,parent,extension);
              INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical)
              VALUES (1,'C:\Target',7,4096,1,0,'complete',0,0,4096),
                     (2,'C:\Retained',6,1,1,0,'complete',0,0,1);
              INSERT INTO directory(id,scope,relative,path_key)
              VALUES (1,1,'','C:\TARGET'), (2,2,'','C:\RETAINED');
              WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4096)
              INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes)
              SELECT 1,1,printf('file%d',i),printf('FILE%d',i),'',0,0 FROM n;
              INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes)
              VALUES (2,2,'kept','KEPT','',0,0);",
        )?;
        prepare_scope_maintenance(&db)?;
        let mut progress = 0;
        let interrupted =
            interruptible(
                &mut db,
                move || {
                    progress += 1;
                    progress >= 5
                },
                |db| {
                    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    tx.execute("UPDATE scope SET generation=99 WHERE id=2", [])?;
                    tx.execute("DELETE FROM scope WHERE id=1", [])?;
                    tx.commit()?;
                    Ok(())
                },
            );
        assert!(matches!(
            interrupted.err().and_then(|error| error.downcast::<rusqlite::Error>().ok()).as_deref(),
            Some(rusqlite::Error::SqliteFailure(error, _))
                if error.code == rusqlite::ErrorCode::OperationInterrupted
        ));
        assert!(db.is_autocommit());
        for (id, generation, files) in [(1, 7, 4096), (2, 6, 1)] {
            let actual: (i64, i64) = db.query_row(
                "SELECT generation,(SELECT count(*) FROM entry WHERE scope=?1)
                 FROM scope WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            assert_eq!(actual, (generation, files));
        }
        Ok(())
    }
}
