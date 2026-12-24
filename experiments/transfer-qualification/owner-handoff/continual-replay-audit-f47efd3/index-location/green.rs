// Actual production store functions and SQLite connection; POSIX stand-ins
// provide actual owned ancestor handles and real filesystem/SQLite data.
// flock is a contention model for the Win32 directory pin lifetime, not a
// claim of NTFS rename or share-mask behavior.
#![allow(dead_code)]
use rusqlite::{Connection,TransactionBehavior};
use std::{io,path::PathBuf};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
mod win_compat {
    use std::fs::{OpenOptions,Metadata};
    pub trait OpenOptionsExt {fn share_mode(&mut self,mask:u32)->&mut Self;fn custom_flags(&mut self,flags:u32)->&mut Self;}
    impl OpenOptionsExt for OpenOptions {fn share_mode(&mut self,_:u32)->&mut Self{self}fn custom_flags(&mut self,_:u32)->&mut Self{self}}
    pub trait MetadataExt {fn file_attributes(&self)->u32;}
    impl MetadataExt for Metadata {fn file_attributes(&self)->u32{0}}
}
mod local_files {
    use std::{cell::RefCell,fs::{self,File},io,path::{Path,PathBuf,Component},os::{fd::AsRawFd,unix::fs::MetadataExt},sync::atomic::{AtomicUsize,Ordering}};
    static NEXT:AtomicUsize=AtomicUsize::new(1);
    #[derive(Debug,Default,Clone)]
    pub struct Metrics {pub walks:usize,pub pins:usize,pub checks:usize,pub drops:Vec<usize>,pub opened:Vec<usize>}
    thread_local!{static METRICS:RefCell<Metrics>=RefCell::new(Metrics::default());}
    pub fn reset(){METRICS.with(|m|*m.borrow_mut()=Metrics::default());}
    pub fn metrics()->Metrics{METRICS.with(|m|m.borrow().clone())}
    fn update(f:impl FnOnce(&mut Metrics)){METRICS.with(|m|f(&mut m.borrow_mut()));}
    unsafe extern "C"{fn flock(fd:i32,operation:i32)->i32;}
    fn lock(file:&File,operation:i32)->io::Result<()> {if unsafe{flock(file.as_raw_fd(),operation)}==0{Ok(())}else{Err(io::Error::last_os_error())}}
    // Test only: ask for incompatible exclusive ownership on independent handle.
    pub fn exclusive(path:&Path)->io::Result<File>{let f=File::open(path)?;lock(&f,2|4)?;Ok(f)}
    pub struct Directory{pub path:PathBuf,pub id:usize,pins:Vec<File>}
    impl Directory {
        pub fn owned_parent(path:&Path)->io::Result<Self>{
            if !path.is_absolute(){return Err(io::ErrorKind::InvalidInput.into());}
            let id=NEXT.fetch_add(1,Ordering::Relaxed);update(|m|{m.walks+=1;m.opened.push(id);});
            let mut cursor=PathBuf::new();let mut pins=Vec::new();
            for component in path.components(){
                if !matches!(component,Component::RootDir|Component::Normal(_)){return Err(io::ErrorKind::InvalidInput.into());}
                cursor.push(component.as_os_str());let metadata=fs::symlink_metadata(&cursor)?;
                if !metadata.is_dir()||metadata.file_type().is_symlink(){return Err(io::ErrorKind::InvalidInput.into());}
                let file=File::open(&cursor)?;lock(&file,1|4)?;pins.push(file);update(|m|m.pins+=1);
            }
            Ok(Self{path:cursor,id,pins})
        }
        pub fn check_index_path(&self,_excluded_attributes:u32)->io::Result<()> {
            for handle in &self.pins {if !handle.metadata()?.is_dir(){return Err(io::ErrorKind::InvalidInput.into());}update(|m|m.checks+=1);}
            Ok(())
        }
    }
    impl Drop for Directory {fn drop(&mut self){update(|m|m.drops.push(self.id));}}
    pub fn open(path:&Path,_read:bool,_share:u32)->io::Result<File>{let m=fs::symlink_metadata(path)?;if m.file_type().is_symlink(){return Err(io::ErrorKind::InvalidInput.into());}File::open(path)}
    pub fn unique_link(file:&File)->io::Result<bool>{Ok(file.metadata()?.nlink()==1)}
}
mod windows {
    use std::{fs::File,io,path::PathBuf};
    pub const UNSAFE_ATTRIBUTES:u32=0;
    pub struct Observation{pub directory:bool}
    pub fn observe_handle(_name:String,handle:&File)->io::Result<Observation>{Ok(Observation{directory:handle.metadata()?.is_dir()})}
    pub fn canonical_scope(parent:&crate::local_files::Directory)->io::Result<PathBuf>{std::fs::canonicalize(&parent.path)}
}

mod store {
use super::*;
use std::fs::{self, File, OpenOptions};
use crate::win_compat::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

const APPLICATION_ID: i64 = 0x52434649;
const SCHEMA_VERSION: i64 = 1;

// Retain the validated directory through opening SQLite; do not throw away
// its ancestor handles only to walk the same path again.
struct Location {
    path: PathBuf,
    parent: local_files::Directory,
}

fn resolve_path(create: bool) -> Result<Option<Location>> {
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
    Ok(Some(Location { path, parent }))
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

    pub(super) fn into_writer(mut self) -> Result<Self> {
        // Keep the original file, parent and reader alive until a new connection
        // succeeds. On failure normal field drop order still releases SQLite first.
        let (db, root, pin) = open_database(&self.path, &self._directory, Access::Update)?;
        self.db = db;
        self.root = root;
        self._database = pin;
        Ok(self)
    }

    pub(super) fn bytes(&self) -> u64 {
        size(&self.path)
    }
}

fn open(location: Location, access: Access) -> Result<Index> {
    let Location { path, parent } = location;
    let (db, root, pin) = open_database(&path, &parent, access)?;
    Ok(Index {
        db,
        root,
        path,
        _database: pin,
        _directory: parent,
    })
}

fn open_database(
    path: &Path,
    parent: &local_files::Directory,
    access: Access,
) -> Result<(Connection, PathBuf, File)> {
    // Recheck attributes at the same admission boundary, including upgrades.
    parent.check_index_path(windows::UNSAFE_ATTRIBUTES)?;
    let root = windows::canonical_scope(parent)?;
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
    use crate::win_compat::MetadataExt;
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
    Ok((db, root, pin))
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
mod owned_tests {
use super::*;
fn location_path(location: &Location)->&Path { &location.path }
use std::{sync::atomic::{AtomicUsize,Ordering},time::Instant};
static UNIQUE:AtomicUsize=AtomicUsize::new(0);
struct Scratch{root:PathBuf,local:PathBuf}
impl Scratch {
    fn new()->Self {
        let root=std::env::temp_dir().join(format!("rc-index-location-owned-{}-{}",std::process::id(),UNIQUE.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&root).unwrap();let local=root.join("Users/Synthetic/AppData/Local");fs::create_dir_all(&local).unwrap();
        std::env::set_var("LOCALAPPDATA",&local);Self{root,local}
    }
    fn path(&self)->PathBuf{self.local.join("ReflexCore/file-intelligence/index.sqlite3")}
    fn parent(&self)->PathBuf{self.path().parent().unwrap().to_path_buf()}
    fn chain_len(&self)->usize{self.local.components().count()}
    fn setup(&self) {
        let index=Index::for_scan().unwrap();enable_writer(&index.db).unwrap();
        index.db.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'synthetic',1,1,1,0,'complete',100,1,17)",[]).unwrap();
        index.db.execute("INSERT INTO directory(id,scope,relative,path_key,files,logical) VALUES(1,1,'','','1',17)",[]).unwrap();
        index.db.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,size,file_id) VALUES(1,1,'notes.txt','NOTES.TXT','TXT',0,0,17,'fixture-id')",[]).unwrap();drop(index);
        assert!(local_files::exclusive(&self.parent()).is_ok());local_files::reset();
    }
}
impl Drop for Scratch{fn drop(&mut self){let _=fs::remove_dir_all(&self.root);}}
fn observed(index:&Index)->(i64,i64,String,i64){index.db.query_row("SELECT s.generation,s.logical,e.name,e.size FROM scope s JOIN entry e ON e.scope=s.id WHERE s.id=1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap()}
#[test]
fn one_search_does_not_repeat_final_directory_chain_walk(){
    let scratch=Scratch::new();scratch.setup();
    let index=Index::required().unwrap();assert_eq!(observed(&index),(1,17,"notes.txt".into(),17));
    let m=local_files::metrics();let d=scratch.chain_len();println!("chain_len={d}; actual {m:?}");
    assert_eq!(m.walks,3,"resolve already pinned final directory; opening SQLite should reuse it");
    assert_eq!(m.pins,3*d+3); // local, ReflexCore, file-intelligence
    assert_eq!(m.checks,4*d+5); // preserve original recheck of all final pins at open boundary
    assert_eq!(m.drops.len(),2);assert!(!m.drops.contains(&index._directory.id));
    drop(index);assert_eq!(local_files::metrics().drops.len(),3);assert!(local_files::exclusive(&scratch.parent()).is_ok());
}
#[test]
fn resolved_location_keeps_exact_final_directory_pinned_until_open(){
    let scratch=Scratch::new();scratch.setup();let location=resolve_path(false).unwrap().unwrap();
    assert_eq!(location_path(&location),scratch.path());
    let before=local_files::metrics();let probe=local_files::exclusive(&scratch.parent());
    println!("resolved metrics={before:?}; exclusive_probe={probe:?}");
    assert!(matches!(probe,Err(ref e) if e.kind()==io::ErrorKind::WouldBlock),"resolved parent lost its pin before SQLite open");
    let index=open(location,Access::Read).unwrap();assert_eq!(observed(&index),(1,17,"notes.txt".into(),17));
    assert_eq!(index._directory.id,*before.opened.last().unwrap());
    drop(index);assert!(local_files::exclusive(&scratch.parent()).is_ok());
}
#[test]
fn delta_upgrade_reuses_parent_but_opens_new_validated_writable_connection(){
    let scratch=Scratch::new();scratch.setup();let old=Index::required().unwrap();assert_eq!(observed(&old),(1,17,"notes.txt".into(),17));
    let old_parent=old._directory.id;local_files::reset();
    let new=old.into_writer().unwrap();let m=local_files::metrics();println!("upgrade previous_parent={old_parent} next_parent={} metrics={m:?}",new._directory.id);
    assert_eq!(m.walks,0);assert_eq!(new._directory.id,old_parent);assert_eq!(m.checks,scratch.chain_len()+2);
    assert!(m.drops.is_empty());assert!(local_files::exclusive(&scratch.parent()).is_err());
    new.db.execute("UPDATE scope SET generation=2 WHERE id=1",[]).unwrap();drop(new);assert_eq!(local_files::metrics().drops,vec![old_parent]);
    assert!(local_files::exclusive(&scratch.parent()).is_ok());let read=Index::required().unwrap();assert_eq!(observed(&read),(2,17,"notes.txt".into(),17));
}
#[test]
fn failed_writer_upgrade_releases_all_pins_without_touching_source_rows(){
    let scratch=Scratch::new();scratch.setup();let old=Index::required().unwrap();let id=old._directory.id;
    let external=Connection::open(scratch.path()).unwrap();external.pragma_update(None,"user_version",2).unwrap();drop(external);
    local_files::reset();let result=old.into_writer();assert!(result.err().unwrap().to_string().contains("Unsupported file-index schema"));
    let m=local_files::metrics();println!("failed upgrade original={id} metrics={m:?}");assert!(m.drops.contains(&id));assert!(local_files::exclusive(&scratch.parent()).is_ok());
    let inspect=Connection::open_with_flags(scratch.path(),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();assert_eq!(inspect.query_row("SELECT generation FROM scope WHERE id=1",[],|r|r.get::<_,i64>(0)).unwrap(),1);assert_eq!(inspect.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),2);
}
#[test]
fn missing_index_search_or_update_never_creates_anything(){
    let scratch=Scratch::new();assert!(!scratch.local.join("ReflexCore").exists());assert!(Index::existing().unwrap().is_none());assert!(Index::for_update().unwrap().is_none());assert!(!scratch.local.join("ReflexCore").exists());
}
#[test]
fn preexisting_sidecar_hardlink_is_refused_and_preserved(){
    let scratch=Scratch::new();scratch.setup();let sidecar=scratch.parent().join("index.sqlite3-journal");let outside=scratch.root.join("owned-marker");fs::write(&outside,b"preserve fixture bytes").unwrap();fs::hard_link(&outside,&sidecar).unwrap();
    assert!(Index::required().err().unwrap().to_string().contains("private ordinary database files"));assert_eq!(fs::read(&outside).unwrap(),b"preserve fixture bytes");assert_eq!(fs::read(&sidecar).unwrap(),b"preserve fixture bytes");
    fs::remove_file(sidecar).unwrap();let index=Index::required().unwrap();assert_eq!(observed(&index),(1,17,"notes.txt".into(),17));
}
#[test]
fn independent_repeated_read_connections_keep_database_results_and_do_not_leak_pins(){
    let scratch=Scratch::new();scratch.setup();let begin=Instant::now();
    for _ in 0..20 {let index=Index::required().unwrap();assert_eq!(observed(&index),(1,17,"notes.txt".into(),17));drop(index);assert!(local_files::exclusive(&scratch.parent()).is_ok());}
    let m=local_files::metrics();println!("20 framed-style fresh reader opens POSIX model ms={:.3} walks={} pins={} checks={} drops={}",begin.elapsed().as_secs_f64()*1000.,m.walks,m.pins,m.checks,m.drops.len());assert_eq!(m.opened.len(),m.drops.len());
}

}
}
