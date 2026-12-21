use super::*;
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

const APPLICATION_ID: i64 = 0x52434649;
const SCHEMA_VERSION: i64 = 1;

fn resolve_path(create: bool) -> Result<Option<PathBuf>> {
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
    Ok(Some(path))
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
        resolve_path(false)?
            .map(|path| open(path, Access::Read))
            .transpose()
    }

    pub(super) fn required() -> Result<Self> {
        Self::existing()?.ok_or_else(|| "The selected index is unavailable.".into())
    }

    pub(super) fn for_scan() -> Result<Self> {
        let path = resolve_path(true)?.ok_or("Local file index directory unavailable")?;
        open(path, Access::Initialize)
    }

    pub(super) fn for_update() -> Result<Option<Self>> {
        resolve_path(false)?
            .map(|path| open(path, Access::Update))
            .transpose()
    }

    pub(super) fn into_writer(self) -> Result<Self> {
        // Delta checked the selection on this reader. Keep its file and
        // directory pinned while obtaining the new connection.
        open(self.path, Access::Update)
    }

    pub(super) fn bytes(&self) -> u64 {
        size(&self.path)
    }
}

fn open(path: PathBuf, access: Access) -> Result<Index> {
    let parent =
        local_files::Directory::owned_parent(path.parent().ok_or("Missing index directory")?)?;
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
                if attrs.directory || !unique_link(&file)? {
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
    if !unique_link(&pin)?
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
    let (id, version) = header(&db)?;
    if access == Access::Initialize && (id, version) == (0, 0) {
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

pub(super) fn interruptible<T>(
    db: &mut Connection,
    stop: impl FnMut() -> bool + Send + 'static,
    operation: impl FnOnce(&mut Connection) -> Result<T>,
) -> Result<T> {
    db.progress_handler(1_000, Some(stop))?;
    let result = operation(db);
    db.progress_handler(0, None::<fn() -> bool>)?;
    // The interrupted hook can also interrupt a transaction's implicit rollback.
    if !db.is_autocommit() {
        db.execute_batch("ROLLBACK")?;
    }
    result
}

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

pub(super) fn unique_link(file: &File) -> io::Result<bool> {
    use ::windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{FileStandardInfo, GetFileInformationByHandleEx, FILE_STANDARD_INFO},
    };
    use std::os::windows::io::AsRawHandle;
    let mut info = FILE_STANDARD_INFO::default();
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileStandardInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    }
    .map_err(io::Error::from)?;
    Ok(info.NumberOfLinks == 1)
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
