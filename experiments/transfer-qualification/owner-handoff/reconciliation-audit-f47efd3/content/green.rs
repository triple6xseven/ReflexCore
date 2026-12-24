// Actual production Scope, Entry, selected_scope, query, SQLite progress
// handler, keyword summarizer and cancellation check are inserted intact.
// Only the Windows file admission and stdin wrapper are portable substitutes;
// an authorizer hook deterministically coordinates a stop at final SQL prepare.
#![allow(dead_code)]
use rusqlite::{Connection,Row,OptionalExtension,params};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value as Json};
use std::{fs,io,path::{Path,PathBuf},time::{Instant,Duration},sync::{Arc,atomic::{AtomicBool,AtomicUsize,Ordering}},cell::RefCell};
use sha2::{Sha256,Digest};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
// Accelerate the same monotonic deadline test; no query algorithm change.
const PREVIEW_TIMEOUT:Duration=Duration::from_secs(1);
mod keywords;
mod live {use super::*; #[derive(Serialize)] pub enum Preference{Disabled}}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Mode {Normal,StopFinalScope,TimeoutFinalScope,StopInitialScope,StopFirstMetadata,StopSecondMetadata,StopDuringRead,ChangeGenerationAfterRead}
#[derive(Clone)]
struct Control { path:PathBuf, mode:Mode, cancel:Arc<AtomicBool>, scope_reads:Arc<AtomicUsize>, file_reads:Arc<AtomicUsize>, metadata_checks:Arc<AtomicUsize>, reopens:Arc<AtomicUsize> }
thread_local! { static FIXTURE:RefCell<Option<Control>>=const{RefCell::new(None)}; }
fn control()->Control{FIXTURE.with(|c|c.borrow().as_ref().unwrap().clone())}
fn until_input_closes()->Arc<AtomicBool>{control().cancel}
fn decode<T:serde::de::DeserializeOwned>(input:&[u8])->Result<T>{Ok(serde_json::from_slice(input)?)}
fn check_preview(cancel:&AtomicBool,deadline:Instant)->Result<()>{Ok(framed_session::check(cancel,deadline)?)}
fn live_scope(scope:&Scope)->Result<local_files::Directory>{let path=PathBuf::from(&scope.root);assert!(path.is_dir());Ok(local_files::Directory{path})}
// Actual generated POSIX file handles with instrumentation. Opening for
// attributes/reading is a portability stand-in, not NTFS share-mode behavior.
struct File(fs::File);
impl File {
    fn reopen(&self)->io::Result<Self>{control().reopens.fetch_add(1,Ordering::SeqCst);Ok(Self(self.0.try_clone()?))}
}
impl io::Read for &File {
    fn read(&mut self,buf:&mut[u8])->io::Result<usize>{
        use std::io::Read;
        let n=(&self.0).read(buf)?;
        if n>0 {
            let c=control();
            c.file_reads.fetch_add(1,Ordering::SeqCst);
            if c.mode==Mode::StopDuringRead {c.cancel.store(true,Ordering::Release);}
            if c.mode==Mode::ChangeGenerationAfterRead {
                // The initial snapshot transaction already ended, as in production.
                Connection::open(&c.path).unwrap().execute("UPDATE scope SET generation=2 WHERE id=1",[]).unwrap();
            }
        }
        Ok(n)
    }
}
mod local_files {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    pub struct Directory{pub path:PathBuf}
    pub fn open(path:&Path,_read:bool,_share:u32)->io::Result<File>{Ok(File(fs::File::open(path)?))}
    pub fn object_identity(file:&File)->io::Result<(u64,u64)>{let m=file.0.metadata()?;Ok((m.dev(),m.ino()))}
    pub fn unique_link(file:&File)->io::Result<bool>{Ok(file.0.metadata()?.nlink()==1)}
}
mod windows {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    pub struct Observation {pub directory:bool,pub size:Option<i64>,pub created:Option<i64>,pub modified:Option<i64>,pub attributes:u32}
    pub fn observe_handle(_name:String,file:&File)->io::Result<Observation>{
        let m=file.0.metadata()?;let c=control();let n=c.metadata_checks.fetch_add(1,Ordering::SeqCst)+1;
        if (n==1 && c.mode==Mode::StopFirstMetadata)||(n==2 && c.mode==Mode::StopSecondMetadata){c.cancel.store(true,Ordering::Release);}
        Ok(Observation{directory:m.is_dir(),size:Some(m.len() as i64),created:Some(m.ctime()),modified:Some(m.mtime()),attributes:0})
    }
    pub fn physical_file_id((v,id):(u64,u64))->(String,String){(format!("{v:016x}"),format!("{id:032x}"))}
}
fn index_parent(root:&local_files::Directory,_entry:&Entry,relative:&str)->Result<local_files::Directory>{Ok(local_files::Directory{path:root.path.join(relative)})}
#[derive(Serialize)]
struct Scope {
    id: i64,
    root: String,
    generation: i64,
    files: i64,
    dirs: i64,
    skipped: i64,
    coverage: String,
    scanned_utc_ms: i64,
    elapsed_ms: i64,
    logical_bytes: i64,
    monitoring: live::Preference,
    #[serde(skip)]
    previous_logical: Option<i64>,
    #[serde(skip)]
    root_volume: Option<String>,
    #[serde(skip)]
    root_file: Option<String>,
}

const SCOPES: &str = "SELECT id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical,previous_logical,root_volume,root_file FROM scope";

fn scope_row(row: &Row) -> rusqlite::Result<Scope> {
    Ok(Scope {
        id: row.get(0)?,
        root: row.get(1)?,
        generation: row.get(2)?,
        files: row.get(3)?,
        dirs: row.get(4)?,
        skipped: row.get(5)?,
        coverage: row.get(6)?,
        scanned_utc_ms: row.get(7)?,
        elapsed_ms: row.get(8)?,
        logical_bytes: row.get(9)?,
        monitoring: live::Preference::Disabled,
        previous_logical: row.get(10)?,
        root_volume: row.get(11)?,
        root_file: row.get(12)?,
    })
}

fn load_scope(db: &Connection, id: i64) -> Result<Scope> {
    let scope = db
        .query_row(&format!("{SCOPES} WHERE id=?"), [id], scope_row)
        .optional()?
        .ok_or("Indexed scope not found")?;
    Ok(scope)
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    name: String,
    directory: String,
    path: String,
    kind: &'static str,
    extension: String,
    size_bytes: Option<i64>,
    allocation_bytes: Option<i64>,
    created_utc_ms: Option<i64>,
    modified_utc_ms: Option<i64>,
    attributes: u32,
    volume_id: Option<String>,
    file_id: Option<String>,
}

const ENTRY_COLUMNS: &str = "e.id,e.name,d.relative,e.is_directory,e.extension,e.size,e.created,e.modified,e.attributes,e.file_id";
const ENTRY_TABLES: &str = "FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope";
const BASE_ENTRY: &str = "e.scope=?";

fn display_path(root: &str, relative: &str) -> String {
    if relative.is_empty() {
        root.to_owned()
    } else if root.ends_with('\\') {
        format!("{root}{relative}")
    } else {
        format!("{root}\\{relative}")
    }
}

fn entry_row(row: &Row, scope: &Scope) -> rusqlite::Result<Entry> {
    let name: String = row.get(1)?;
    let relative: String = row.get(2)?;
    let is_dir: bool = row.get(3)?;
    let directory = display_path(&scope.root, &relative);
    let path = display_path(&directory, &name);
    Ok(Entry {
        id: row.get(0)?,
        name,
        directory,
        path,
        kind: if is_dir { "directory" } else { "file" },
        extension: row.get::<_, String>(4)?.to_lowercase(),
        size_bytes: row.get(5)?,
        created_utc_ms: row.get(6)?,
        modified_utc_ms: row.get(7)?,
        attributes: row.get(8)?,
        file_id: row.get(9)?,
        volume_id: scope.root_volume.clone(),
        allocation_bytes: None,
    })
}


mod framed_session {
use super::*;
pub(super) fn check(cancel: &AtomicBool, deadline: Instant) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "File search cancelled",
        ));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "File search exceeded its time limit",
        ));
    }
    Ok(())
}

}
mod store {
use super::*;
pub(super) struct Index {pub(super) db:Connection}
impl Index {
    pub(super) fn existing()->Result<Option<Self>> {
        use rusqlite::hooks::{AuthAction,AuthContext,Authorization};
        let c=control();
        let mut db=Connection::open_with_flags(&c.path,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.authorizer(Some(move |ctx:AuthContext<'_>| {
            if matches!(ctx.action,AuthAction::Read{table_name:"scope",column_name:"root"}) {
                let n=c.scope_reads.fetch_add(1,Ordering::SeqCst)+1;
                if (n==2 && c.mode==Mode::StopFinalScope)||(n==1 && c.mode==Mode::StopInitialScope) {
                    c.cancel.store(true,Ordering::Release);
                }
                if n==2 && c.mode==Mode::TimeoutFinalScope {
                    std::thread::sleep(PREVIEW_TIMEOUT+Duration::from_millis(10));
                }
            }
            Authorization::Allow
        }))?;
        Ok(Some(Self{db}))
    }
}
// Configure a fresh fixture database with the production schema.
pub(super) fn initialize(db:&Connection)->Result<()>{db.execute_batch(SCHEMA)?;Ok(())}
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

}
mod content {
use super::*;
use std::io::Read;
use keywords::{normalize,summarize,MAX_FILES,MAX_FILE_BYTES};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    query_id: i64,
    scope: i64,
    generation: i64,
    root: String,
    scanned_utc_ms: i64,
    terms: Vec<String>,
}

fn matches_metadata(entry: &Entry, file: &File) -> Result<bool> {
    let observed = windows::observe_handle(entry.name.clone(), file)?;
    let (volume, identity) = windows::physical_file_id(local_files::object_identity(file)?);
    Ok(!observed.directory
        && entry.volume_id.as_ref() == Some(&volume)
        && entry.file_id.as_ref() == Some(&identity)
        && entry.size_bytes == observed.size
        && entry.created_utc_ms == observed.created
        && entry.modified_utc_ms == observed.modified
        && entry.attributes == observed.attributes
        && local_files::unique_link(file)?)
}

fn read_text(
    root: &local_files::Directory,
    entry: &Entry,
    relative: &str,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<Vec<u8>> {
    let Some(size) = entry
        .size_bytes
        .and_then(|size| u64::try_from(size).ok())
        .filter(|&size| size <= MAX_FILE_BYTES)
    else {
        return Err("File is outside the content size limit".into());
    };
    let parent = index_parent(root, entry, relative)?;
    let attributes = local_files::open(&parent.path.join(&entry.name), false, 1)?;
    if !matches_metadata(entry, &attributes)? {
        return Err("Indexed file changed".into());
    }

    // Attribute/path acquisition may have blocked. Refuse a stopped request
    // before acquiring a content handle, and again before reading its bytes.
    check_preview(cancel, deadline)?;
    // Reopen the inspected object itself. Keep both handles and the parent
    // chain held so a replaced name cannot redirect the data read.
    let file = attributes.reopen()?;
    if !matches_metadata(entry, &file)? {
        return Err("Indexed file changed".into());
    }
    check_preview(cancel, deadline)?;
    let mut bytes = Vec::with_capacity(size as usize);
    (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    check_preview(cancel, deadline)?;
    if bytes.len() as u64 != size || !matches_metadata(entry, &file)? {
        return Err("Indexed file changed during content verification".into());
    }
    Ok(bytes)
}

fn selected_scope(db: &Connection, request: &Request) -> Result<Scope> {
    let scope = load_scope(db, request.scope)?;
    if scope.generation != request.generation
        || scope.root != request.root
        || scope.scanned_utc_ms != request.scanned_utc_ms
    {
        return Err("Content request does not match the selected snapshot".into());
    }
    if scope.root_volume.is_none() || scope.root_file.is_none() {
        return Err("Index this folder again to verify its physical identity".into());
    }
    Ok(scope)
}

pub(super) fn query(input: &[u8]) -> Result<Json> {
    let request: Request = decode(input)?;
    if request.query_id <= 0 || request.scope <= 0 || request.generation <= 0 {
        return Err("Select an indexed folder for content search".into());
    }
    let terms = normalize(&request.terms)?;
    let cancel = until_input_closes();
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    let mut reader =
        store::Index::existing()?.ok_or("Index a folder before searching its contents")?;
    let stopped = Arc::clone(&cancel);
    let (scope, mut entries) = store::interruptible(
        &mut reader.db,
        move || stopped.load(Ordering::Acquire) || Instant::now() >= deadline,
        |db| {
            let tx = db.transaction()?;
            let scope = selected_scope(&tx, &request)?;
            let entries = {
                let mut statement = tx.prepare(&format!(
                    "SELECT {ENTRY_COLUMNS},d.relative {ENTRY_TABLES}
                     WHERE e.scope=? AND NOT e.is_directory AND e.extension IN ('TXT','MD')
                     ORDER BY e.id LIMIT ?"
                ))?;
                let rows = statement
                    .query_map(params![scope.id, (MAX_FILES + 1) as i64], |row| {
                        Ok((entry_row(row, &scope)?, row.get::<_, String>(10)?))
                    })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            tx.commit()?;
            Ok((scope, entries))
        },
    )?;
    let root = live_scope(&scope)?;
    let truncated = entries.len() > MAX_FILES;
    entries.truncate(MAX_FILES);
    let sampled = entries.len();
    let mut verified = 0;
    let mut matches = Vec::new();
    for (entry, relative) in entries {
        check_preview(&cancel, deadline)?;
        let Ok(bytes) = read_text(&root, &entry, &relative, &cancel, deadline) else {
            continue;
        };
        let Ok(evidence) = summarize(&bytes, terms.clone()) else {
            continue;
        };
        verified += 1;
        if evidence.matched {
            matches.push(json!({"entry": entry, "evidence": evidence}));
        }
    }
    check_preview(&cancel, deadline)?;
    let current = selected_scope(&reader.db, &request)?;
    if current.root_volume != scope.root_volume || current.root_file != scope.root_file {
        return Err("The selected indexed folder changed".into());
    }
    let output = json!({
        "query_id": request.query_id, "scope": scope.id, "generation": scope.generation,
        "root": scope.root, "scanned_utc_ms": scope.scanned_utc_ms, "coverage": scope.coverage,
        "sampled": sampled, "verified": verified, "truncated": truncated, "matches": matches
    });
    // The final scope read can outlive the last cancellation/deadline check.
    check_preview(&cancel, deadline)?;
    Ok(output)
}
}
#[cfg(test)]
mod tests {
use super::*;
static UNIQUE:AtomicUsize=AtomicUsize::new(0);
const TEXT:&[u8]=b"Alpha alpha Beta\n";
struct Scratch(PathBuf);
impl Drop for Scratch{fn drop(&mut self){FIXTURE.with(|c|c.borrow_mut().take());let _=fs::remove_dir_all(&self.0);}}
fn run(mode:Mode,terms:&[&str])->(Result<Json>,Control,Scratch){
    let path=std::env::temp_dir().join(format!("rc-content-owned-{}-{}",std::process::id(),UNIQUE.fetch_add(1,Ordering::Relaxed)));
    fs::create_dir(&path).unwrap();let scratch=Scratch(path.clone());let root=path.join("selected");fs::create_dir(&root).unwrap();fs::write(root.join("notes.txt"),TEXT).unwrap();
    let c=Control{path:path.join("index.sqlite3"),mode,cancel:Arc::default(),scope_reads:Arc::default(),file_reads:Arc::default(),metadata_checks:Arc::default(),reopens:Arc::default()};
    let db=Connection::open(&c.path).unwrap();store::initialize(&db).unwrap();
    use std::os::unix::fs::MetadataExt;
    let m=fs::metadata(root.join("notes.txt")).unwrap();let (volume,file_id)=windows::physical_file_id((m.dev(),m.ino()));
    db.pragma_update(None,"journal_mode","WAL").unwrap();
    db.execute("INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,?,?,'r',1,1,1,0,'complete',100,1,?)",params![root.to_str().unwrap(),volume,TEXT.len() as i64]).unwrap();
    db.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(1,1,'',?)",[root.to_str().unwrap()]).unwrap();
    db.execute("INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id) VALUES(1,1,1,'notes.txt','NOTES.TXT','TXT',0,?,?,?,0,?)",params![TEXT.len() as i64,m.ctime(),m.mtime(),file_id]).unwrap();drop(db);
    FIXTURE.with(|x|*x.borrow_mut()=Some(c.clone()));
    let request=json!({"query_id":8,"scope":1,"generation":1,"root":root,"scanned_utc_ms":100,"terms":terms});
    let result=content::query(&serde_json::to_vec(&request).unwrap());
    assert_eq!(fs::read(root.join("notes.txt")).unwrap(),TEXT);
    println!("mode={mode:?}; scope_reads={}; file_reads={}; cancel={}; result={result:?}",c.scope_reads.load(Ordering::SeqCst),c.file_reads.load(Ordering::SeqCst),c.cancel.load(Ordering::Acquire));
    println!("metadata_checks={}; reopens={}",c.metadata_checks.load(Ordering::SeqCst),c.reopens.load(Ordering::SeqCst));
    (result,c,scratch)
}
fn io_kind(r:Result<Json>)->Option<io::ErrorKind>{r.err().and_then(|e|e.downcast::<io::Error>().ok()).map(|e|e.kind())}
#[test]
fn final_sql_validation_cannot_return_success_after_cancel(){
    let (result,c,_root)=run(Mode::StopFinalScope,&["alpha","beta"]);
    assert_eq!(c.scope_reads.load(Ordering::SeqCst),2);assert_eq!(c.file_reads.load(Ordering::SeqCst),1);assert!(c.cancel.load(Ordering::Acquire));
    assert_eq!(io_kind(result),Some(io::ErrorKind::Interrupted));
}
#[test]
fn final_sql_validation_cannot_return_success_after_deadline(){
    let (result,c,_root)=run(Mode::TimeoutFinalScope,&["alpha","beta"]);
    assert_eq!(c.scope_reads.load(Ordering::SeqCst),2);assert_eq!(c.file_reads.load(Ordering::SeqCst),1);
    assert_eq!(io_kind(result),Some(io::ErrorKind::TimedOut));
}
#[test]
fn normal_query_keeps_actual_keyword_evidence(){
    let (result,c,_root)=run(Mode::Normal,&["alpha","beta"]);let v=result.unwrap();
    assert_eq!(v["sampled"],1);assert_eq!(v["verified"],1);assert_eq!(v["truncated"],false);assert_eq!(v["matches"].as_array().unwrap().len(),1);
    assert_eq!(v["matches"][0]["evidence"]["sha256"],format!("{:x}",Sha256::digest(TEXT)));
    assert_eq!(v["matches"][0]["evidence"]["terms"],json!([{"term":"alpha","count":2},{"term":"beta","count":1}]));
    assert_eq!(c.scope_reads.load(Ordering::SeqCst),2);assert_eq!(c.file_reads.load(Ordering::SeqCst),1);
}
#[test]
fn normal_nonmatching_query_retains_verification_count(){
    let (result,c,_root)=run(Mode::Normal,&["gamma"]);let v=result.unwrap();assert_eq!(v["verified"],1);assert_eq!(v["matches"],json!([]));assert_eq!(c.scope_reads.load(Ordering::SeqCst),2);
}
#[test]
fn early_cancel_refuses_without_reading_content(){
    let (result,c,_root)=run(Mode::StopInitialScope,&["alpha"]);assert!(result.is_err());assert_eq!(c.file_reads.load(Ordering::SeqCst),0);
}
#[test]
fn committed_generation_change_after_read_is_still_refused(){
    let (result,c,_root)=run(Mode::ChangeGenerationAfterRead,&["alpha"]);assert!(result.unwrap_err().to_string().contains("does not match the selected snapshot"));assert_eq!(c.file_reads.load(Ordering::SeqCst),1);assert_eq!(c.scope_reads.load(Ordering::SeqCst),2);
}
#[test]
fn known_stop_at_attribute_admission_never_reopens_or_reads(){
    let (result,c,_root)=run(Mode::StopFirstMetadata,&["alpha"]);
    assert_eq!(io_kind(result),Some(io::ErrorKind::Interrupted));
    assert_eq!(c.metadata_checks.load(Ordering::SeqCst),1);
    assert_eq!(c.reopens.load(Ordering::SeqCst),0);
    assert_eq!(c.file_reads.load(Ordering::SeqCst),0);
}
#[test]
fn known_stop_after_content_handle_verification_never_reads_bytes(){
    let (result,c,_root)=run(Mode::StopSecondMetadata,&["alpha"]);
    assert_eq!(io_kind(result),Some(io::ErrorKind::Interrupted));
    assert_eq!(c.metadata_checks.load(Ordering::SeqCst),2);
    assert_eq!(c.reopens.load(Ordering::SeqCst),1);
    assert_eq!(c.file_reads.load(Ordering::SeqCst),0);
}
#[test]
fn stop_during_blocking_read_discards_bytes_without_further_metadata(){
    let (result,c,_root)=run(Mode::StopDuringRead,&["alpha"]);
    assert_eq!(io_kind(result),Some(io::ErrorKind::Interrupted));
    assert_eq!(c.file_reads.load(Ordering::SeqCst),1);
    assert_eq!(c.metadata_checks.load(Ordering::SeqCst),2);
}

}
