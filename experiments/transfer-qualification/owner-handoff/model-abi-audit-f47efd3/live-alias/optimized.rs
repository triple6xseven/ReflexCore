// Actual reconciliation, SqlScan, scan_walk, scope/preference queries and
// store schema. POSIX adapter supplies real fixture files and hardlink IDs;
// it does not claim Windows notification delivery or native NTFS cache quirks.
#![allow(dead_code)]
use rusqlite::{Connection,Row,OptionalExtension,TransactionBehavior,params};
use serde::{Deserialize,Serialize};
use std::{fs,io,fs::File,path::{Path,PathBuf},collections::BTreeSet,sync::atomic::{AtomicBool,AtomicUsize,Ordering},time::{Instant,SystemTime,UNIX_EPOCH},os::unix::fs::MetadataExt};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
mod scan_walk;
use scan_walk::{extension,Totals,MAX_DEPTH,MAX_ENTRIES};
#[derive(Debug,PartialEq,Eq)] struct Change{action:u32,path:PathBuf}
fn now_ms()->i64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64}
// All fixture directories are root or one component deep. The candidate's
// exact Win32 binary range over nested backslashes is separately SQL tested.
fn live_scope(scope:&Scope)->Result<local_files::Directory>{
    let root=windows::scope(Path::new(&scope.root))?;let (v,id)=windows::physical_file_id(local_files::object_identity(root.index_handle()?)?);
    if scope.root_volume.as_deref()!=Some(&v)||scope.root_file.as_deref()!=Some(&id){return Err("root changed".into());}Ok(root)
}
mod local_files {
    use super::*;
    pub struct Directory{pub path:PathBuf,handle:File}
    impl Directory {
        pub fn open(path:&Path)->io::Result<Self>{let handle=File::open(path)?;if !handle.metadata()?.is_dir(){return Err(io::ErrorKind::InvalidInput.into());}Ok(Self{path:path.to_owned(),handle})}
        pub fn index_handle(&self)->io::Result<&File>{Ok(&self.handle)}
    }
    pub fn object_identity(file:&File)->io::Result<(u64,u64)>{let m=file.metadata()?;Ok((m.dev(),m.ino()))}
    pub fn open(path:&Path,_read:bool,_share:u32)->io::Result<File>{File::open(path)}
}
mod windows {
    use super::*;
    #[derive(Debug,PartialEq,Eq)]
    pub struct Observation {pub name:String,pub directory:bool,pub size:Option<i64>,pub created:Option<i64>,pub modified:Option<i64>,pub attributes:u32,pub identity:Option<String>}
    pub enum Child {Entry(Observation)}
    pub fn physical_file_id((v,id):(u64,u64))->(String,String){(format!("{v:016x}"),format!("{id:032x}"))}
    fn identity(m:&fs::Metadata)->String {physical_file_id((m.dev(),m.ino())).1}
    fn observation(name:String,m:fs::Metadata)->Observation {
        Observation{name,directory:m.is_dir(),size:m.is_file().then_some(m.len() as i64),created:Some(m.ctime()),modified:Some(m.mtime()),attributes:0,identity:Some(identity(&m))}
    }
    pub fn observe_handle(name:String,handle:&File)->io::Result<Observation>{
        // Observe actual alias object metadata, not a fabricated database row.
        Ok(observation(name,handle.metadata()?))
    }
    pub fn scope(path:&Path)->io::Result<local_files::Directory>{local_files::Directory::open(path)}
    pub fn open_directory(path:&Path)->io::Result<File>{let file=File::open(path)?;if !file.metadata()?.is_dir(){return Err(io::ErrorKind::InvalidInput.into());}Ok(file)}
    pub fn fold(text:&str)->String{text.chars().map(|c|{let mut mapped=c.to_uppercase();let first=mapped.next().unwrap_or(c);if mapped.next().is_none(){first}else{c}}).collect()}
    pub struct Entries {handle:File,reader:Option<std::vec::IntoIter<fs::DirEntry>>}
    impl Entries {
        pub fn new(handle:File)->Self{Self{handle,reader:None}}
        pub fn handle(&self)->&File{&self.handle}
        pub fn next(&mut self,path:&Path)->io::Result<Option<Child>> {
            if self.reader.is_none(){let mut entries=fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;entries.sort_by_key(|e|e.file_name());self.reader=Some(entries.into_iter());}
            self.reader.as_mut().unwrap().next().map(|e|Ok(Child::Entry(observation(e.file_name().to_str().unwrap().into(),e.metadata()?)))).transpose()
        }
    }
}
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

struct SqlScan<'a> {
    scope: i64,
    insert_dir: rusqlite::Statement<'a>,
    insert_entry: rusqlite::Statement<'a>,
    save_totals: rusqlite::Statement<'a>,
}

impl<'a> SqlScan<'a> {
    fn new(db: &'a Connection, scope: i64) -> Result<Self> {
        Ok(Self {
            scope,
            insert_dir: db.prepare("INSERT INTO directory(scope,relative,path_key) VALUES (?,?,?)")?,
            insert_entry: db.prepare("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id) VALUES(?,?,?,?,?,?,?,?,?,?,?)")?,
            save_totals: db.prepare("UPDATE directory SET logical=?, files=? WHERE id=?")?,
        })
    }
}

impl scan_walk::Sink for SqlScan<'_> {
    type DirectoryId = i64;

    fn directory(&mut self, relative: &str, key: String) -> Result<i64> {
        Ok(self.insert_dir.insert(params![self.scope, relative, key])?)
    }

    fn entry(
        &mut self,
        parent: i64,
        entry: windows::Observation,
        _directory: Option<&std::fs::File>,
    ) -> Result<()> {
        self.insert_entry.execute(params![
            self.scope,
            parent,
            entry.name,
            windows::fold(&entry.name),
            extension(&entry.name, entry.directory),
            entry.directory,
            entry.size,
            entry.created,
            entry.modified,
            entry.attributes,
            entry.identity,
        ])?;
        Ok(())
    }

    fn totals(&mut self, id: i64, totals: &Totals) -> Result<()> {
        self.save_totals
            .execute(params![totals.logical, totals.files, id])?;
        Ok(())
    }
}

type ScanWork<'work, 'db> = scan_walk::ScanWork<'work, SqlScan<'db>>;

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


mod store { use super::*;
pub(super) fn has_parent_search(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema
         WHERE type='index' AND name='entry_parent_extension')",
        [],
        |row| row.get(0),
    )?)
}

}
const MAX_BATCH_EVENTS: usize = 2048;
const MAX_BATCH_DIRS: usize = 48;
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preference {
    Enabled,
    Paused,
    Disabled,
}

impl Preference {
    fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Paused => "paused",
            Self::Disabled => "disabled",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    scope: i64,
    mode: Preference,
}

pub(crate) fn preference(db: &Connection, scope: i64) -> Result<Preference> {
    let present: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='monitor_preference')",
        [], |row| row.get(0),
    )?;
    if !present {
        return Ok(Preference::Disabled);
    }
    let mode: Option<String> = db
        .query_row(
            "SELECT mode FROM monitor_preference WHERE scope=?",
            [scope],
            |row| row.get(0),
        )
        .optional()?;
    match mode.as_deref() {
        Some("enabled") => Ok(Preference::Enabled),
        Some("paused") => Ok(Preference::Paused),
        None => Ok(Preference::Disabled),
        _ => Err("Invalid stored monitor preference".into()),
    }
}


mod live {
use super::*;
pub(super) use super::Preference;
use super::*;
use std::collections::BTreeMap;

const MAX_DIRECT_ENTRIES: usize = 32_768;

struct DirectoryRow {
    id: i64,
    files: i64,
    logical: i64,
}

fn relative_name(path: &Path) -> Result<&str> {
    Ok(path.to_str().ok_or("Unsupported relative directory name")?)
}

fn find_directory(db: &Connection, scope: i64, path: &Path) -> Result<Option<DirectoryRow>> {
    Ok(db
        .query_row(
            "SELECT id,files,logical FROM directory WHERE scope=? AND relative=?",
            params![scope, relative_name(path)?],
            |row| {
                Ok(DirectoryRow {
                    id: row.get(0)?,
                    files: row.get(1)?,
                    logical: row.get(2)?,
                })
            },
        )
        .optional()?)
}

fn expand_events(
    db: &Connection,
    scope: &Scope,
    root: &Path,
    changes: &[Change],
    parents: &mut BTreeSet<PathBuf>,
) -> Result<(BTreeSet<PathBuf>, BTreeSet<String>)> {
    let mut rebuild = BTreeSet::new();
    let mut refresh = BTreeSet::new();
    for change in changes {
        let Some((parent, name)) = change.path.parent().zip(change.path.file_name()) else {
            continue;
        };
        let Some(dir) = find_directory(db, scope.id, parent)? else {
            continue;
        };
        let name = name.to_str().ok_or("Unsupported notification name")?;
        let original: Option<(bool, Option<String>)> = db
            .query_row(
                "SELECT is_directory,file_id FROM entry WHERE scope=? AND parent=? AND name=?",
                params![scope.id, dir.id, name],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if original.as_ref().is_some_and(|(directory, _)| *directory) {
            if change.action == 3 {
                parents.insert(change.path.clone());
            } else {
                // A subtree may have left the watched root, changed outside it
                // and returned with the same name and identity.
                rebuild.insert(change.path.clone());
            }
        } else {
            let mut ids = BTreeSet::new();
            if let Some((false, Some(identity))) = original {
                ids.insert(identity);
            }
            // Fresh identity finds existing aliases when a new name linked to
            // an already indexed file was used for the modification.
            if let Ok(pinned) = windows::scope(&root.join(parent)) {
                if let Ok(handle) = local_files::open(&pinned.path.join(name), false, 7) {
                    if let Ok(witness) = windows::observe_handle(name.to_owned(), &handle) {
                        if !witness.directory {
                            ids.extend(witness.identity);
                        }
                    }
                }
            }
            refresh.extend(ids);
        }
        if parents.len() > MAX_BATCH_DIRS {
            return Err("The notification batch exceeds the affected-directory limit".into());
        }
    }
    Ok((rebuild, refresh))
}

pub(super) fn apply(
    db: &mut Connection,
    expected: &Scope,
    changes: &[Change],
    parents: &mut BTreeSet<PathBuf>,
    private_dir: &Path,
    cancel: &AtomicBool,
) -> Result<Scope> {
    let entered = Instant::now();
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let scope = load_scope(&tx, expected.id)?;
    if scope.generation != expected.generation
        || scope.root_volume != expected.root_volume
        || scope.root_file != expected.root_file
        || preference(&tx, scope.id)? != Preference::Enabled
    {
        return Err("Snapshot or monitoring authority changed during reconciliation".into());
    }
    let root = live_scope(&scope)?;
    let (rebuild, mut refresh) = expand_events(&tx, &scope, &root.path, changes, parents)?;
    let mut walk: Vec<_> = parents.iter().collect();
    walk.sort_by_key(|path| path.components().count());
    let mut reconciled = BTreeSet::new();
    let mut sink = SqlScan::new(&tx, scope.id)?;
    let mut work = ScanWork::new(&mut sink, private_dir, cancel);
    work.files = scope.files;
    work.dirs = scope.dirs;
    for relative in walk {
        check_cancel(cancel)?;
        let Some(current) = find_directory(&tx, scope.id, relative)? else {
            if relative
                .ancestors()
                .skip(1)
                .any(|ancestor| reconciled.contains(ancestor))
            {
                // A parent was just re-enumerated and no longer owns this path,
                // or an intermediate ancestor was removed by the same batch.
                continue;
            }
            return Err("Affected directory has no indexed parent witness".into());
        };
        update_directory(
            &tx,
            &mut work,
            &root.path,
            relative,
            &current,
            &rebuild,
            &mut refresh,
            cancel,
        )?;
        reconciled.insert(relative.as_path());
    }
    let mut touched = RecheckedAliases::new(&tx, &scope, &root.path, cancel, MAX_BATCH_EVENTS)?;
    touched.refresh_incremental(&refresh)?;
    drop(touched);
    check_cancel(cancel)?;
    let complete = scope.coverage == "complete" && work.skipped == 0;
    let coverage = if complete { "complete" } else { "partial" };
    let total = find_directory(&tx, scope.id, Path::new(""))?.ok_or("Indexed root missing")?;
    let generation = scope
        .generation
        .checked_add(1)
        .ok_or("Index generation overflow")?;
    if total.files != work.files {
        return Err("Reconciled file counts disagree".into());
    }
    tx.execute(
        "UPDATE scope SET generation=?,files=?,dirs=?,skipped=?,coverage=?,scanned_ms=?,elapsed_ms=?,
         logical=?,previous_logical=? WHERE id=?",
        params![generation,work.files,work.dirs,scope.skipped.saturating_add(work.skipped),coverage,now_ms(),
            entered.elapsed().as_millis() as i64,total.logical,complete.then_some(scope.logical_bytes),scope.id],
    )?;
    check_cancel(cancel)?;
    let mut updated = load_scope(&tx, scope.id)?;
    updated.monitoring = Preference::Enabled;
    drop(sink);
    tx.commit()?;
    Ok(updated)
}

pub(super) fn refresh_snapshot_aliases(
    db: &Connection,
    scope: &Scope,
    root: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT file_id FROM entry WHERE scope=? AND file_id IS NOT NULL AND NOT is_directory
         GROUP BY file_id HAVING count(*)>1",
    )?;
    let rows = stmt.query_map([scope.id], |row| row.get::<_, String>(0))?;
    let mut touched = RecheckedAliases::new(db, scope, root, cancel, MAX_DIRECT_ENTRIES)?;
    for identity in rows {
        touched.refresh(&identity?)?;
    }
    let total = find_directory(db, scope.id, Path::new(""))?.ok_or("Indexed root missing")?;
    db.execute(
        "UPDATE scope SET logical=? WHERE id=?",
        params![total.logical, scope.id],
    )?;
    Ok(())
}

// NTFS directory entries for individual hard links can retain different
// sizes and timestamps. Re-open only the distinct affected names for
// attributes and verify their identity before replacing cached metadata.
struct RecheckedAliases<'a> {
    db: &'a Connection,
    scope: &'a Scope,
    root: &'a Path,
    cancel: &'a AtomicBool,
    remaining: usize,
    find: rusqlite::Statement<'a>,
}

impl<'a> RecheckedAliases<'a> {
    fn new(
        db: &'a Connection,
        scope: &'a Scope,
        root: &'a Path,
        cancel: &'a AtomicBool,
        limit: usize,
    ) -> Result<Self> {
        Ok(Self {
            db,
            scope,
            root,
            cancel,
            remaining: limit,
            find: db.prepare(
                "SELECT e.id,d.relative,e.name,e.size,e.created,e.modified,e.attributes
                 FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope
                 WHERE e.scope=? AND e.file_id=? AND e.file_id IS NOT NULL AND NOT e.is_directory
                 LIMIT ?",
            )?,
        })
    }

    fn refresh(&mut self, identity: &str) -> Result<()> {
        let rows = self
            .find
            .query_map(
                params![self.scope.id, identity, (self.remaining + 1) as i64],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        windows::Observation {
                            name: row.get(2)?,
                            directory: false,
                            size: row.get(3)?,
                            created: row.get(4)?,
                            modified: row.get(5)?,
                            attributes: row.get(6)?,
                            identity: Some(identity.to_owned()),
                        },
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        self.recheck_rows(rows)
    }

    fn refresh_incremental(&mut self, identities: &BTreeSet<String>) -> Result<()> {
        check_cancel(self.cancel)?;
        if identities.is_empty() {
            return Ok(());
        }
        // Each bounded event can contribute an old and a current identity.
        if identities.len() > MAX_BATCH_EVENTS * 2 {
            return Err("Too many affected file identities to revalidate safely".into());
        }
        let source = alias_entry_source(self.db, self.scope.id)?;
        let marks = std::iter::repeat_n("?", identities.len())
            .collect::<Vec<_>>()
            .join(",");
        let mut values = Vec::with_capacity(identities.len() + 2);
        values.push(rusqlite::types::Value::Integer(self.scope.id));
        values.extend(identities.iter().cloned().map(rusqlite::types::Value::Text));
        values.push(rusqlite::types::Value::Integer((self.remaining + 1) as i64));
        let rows = {
            let mut statement = self.db.prepare(&format!(
                "SELECT e.id,d.relative,e.name,e.size,e.created,e.modified,e.attributes,e.file_id
                 FROM {source} CROSS JOIN directory d ON d.id=e.parent AND d.scope=e.scope
                 WHERE e.scope=? AND e.file_id IN ({marks}) AND e.file_id IS NOT NULL AND NOT e.is_directory
                 LIMIT ?"
            ))?;
            let rows = statement
                .query_map(rusqlite::params_from_iter(values), |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        windows::Observation {
                            name: row.get(2)?,
                            directory: false,
                            size: row.get(3)?,
                            created: row.get(4)?,
                            modified: row.get(5)?,
                            attributes: row.get(6)?,
                            identity: Some(row.get(7)?),
                        },
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        self.recheck_rows(rows)
    }

    fn recheck_rows(&mut self, rows: Vec<(i64, String, windows::Observation)>) -> Result<()> {
        check_cancel(self.cancel)?;
        self.remaining = self
            .remaining
            .checked_sub(rows.len())
            .ok_or("Too many aliases to revalidate safely")?;
        for (id, relative, recorded) in rows {
            check_cancel(self.cancel)?;
            let path = Path::new(&relative);
            let parent = windows::scope(&self.root.join(path))?;
            let handle = local_files::open(&parent.path.join(&recorded.name), false, 3)?;
            let observed = windows::observe_handle(recorded.name.clone(), &handle)?;
            if observed.directory || observed.identity != recorded.identity {
                return Err("File identity changed during attribute verification".into());
            }
            if recorded != observed {
                self.db.execute(
                    "UPDATE entry SET size=?,created=?,modified=?,attributes=? WHERE id=? AND scope=?",
                    params![observed.size, observed.created, observed.modified, observed.attributes, id, self.scope.id],
                )?;
                change_totals(
                    self.db,
                    self.scope.id,
                    path,
                    0,
                    observed.size.unwrap_or(0) - recorded.size.unwrap_or(0),
                )?;
            }
        }
        Ok(())
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err("File monitoring cancelled".into());
    }
    Ok(())
}

fn prior_children(
    db: &Connection,
    scope: i64,
    parent: i64,
) -> Result<BTreeMap<String, (i64, windows::Observation)>> {
    let mut stmt = db.prepare(
        "SELECT id,name,is_directory,size,created,modified,attributes,file_id
         FROM entry WHERE scope=? AND parent=? LIMIT ?",
    )?;
    let rows = stmt.query_map(
        params![scope, parent, MAX_DIRECT_ENTRIES as i64 + 1],
        |row| {
            Ok((
                row.get(0)?,
                windows::Observation {
                    name: row.get(1)?,
                    directory: row.get(2)?,
                    size: row.get(3)?,
                    created: row.get(4)?,
                    modified: row.get(5)?,
                    attributes: row.get(6)?,
                    identity: row.get(7)?,
                },
            ))
        },
    )?;
    let mut result = BTreeMap::new();
    for row in rows {
        let (id, item) = row?;
        if result.len() >= MAX_DIRECT_ENTRIES
            || result.insert(item.name.clone(), (id, item)).is_some()
        {
            return Err(
                "Directory exceeds bounded reconciliation or contains ambiguous entries".into(),
            );
        }
    }
    Ok(result)
}

// Single-scope indexes do not filter rows and can cause scattered table
// lookups in size/name order. Retain the scope index for multi-scope stores.
fn alias_entry_source(db: &Connection, scope: i64) -> Result<&'static str> {
    let only_scope: bool = db.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM scope WHERE id<>?)",
        [scope],
        |row| row.get(0),
    )?;
    Ok(if only_scope {
        "entry e NOT INDEXED"
    } else {
        "entry e"
    })
}

// Directory notifications identify the subtree, not every contained file.
// Capture known aliases before deleting old rows and after inserting new
// rows. Only IDs shared within this scope need extra handle revalidation.
fn remember_tree_aliases(
    db: &Connection,
    scope: i64,
    relative: &Path,
    refresh: &mut BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<()> {
    check_cancel(cancel)?;
    let relative = relative_name(relative)?;
    let first = format!("{relative}\\");
    let last = format!("{relative}]");
    let source = alias_entry_source(db, scope)?;
    // Use the existing (scope,parent,extension) lookup to visit only files
    // in the selected directory range. Older stores without that index keep
    // the original join order instead of forcing a scan per directory.
    let from = if store::has_parent_search(db)? {
        "directory d CROSS JOIN entry child ON child.parent=d.id AND child.scope=d.scope"
    } else {
        "entry child JOIN directory d ON d.id=child.parent AND d.scope=child.scope"
    };
    let mut statement = db.prepare(&format!(
        "SELECT e.file_id FROM {source} WHERE e.scope=? AND e.file_id IS NOT NULL AND NOT e.is_directory
         AND e.file_id IN (
             SELECT child.file_id FROM {from}
             WHERE child.scope=? AND child.file_id IS NOT NULL AND NOT child.is_directory
               AND (d.relative=? OR (d.relative>=? AND d.relative<?))
         ) GROUP BY e.file_id HAVING count(*)>1 LIMIT ?"
    ))?;
    let rows = statement.query_map(
        params![
            scope,
            scope,
            relative,
            first,
            last,
            (MAX_BATCH_EVENTS + 1) as i64
        ],
        |row| row.get::<_, String>(0),
    )?;
    for identity in rows {
        check_cancel(cancel)?;
        refresh.insert(identity?);
        if refresh.len() > MAX_BATCH_EVENTS {
            return Err("Too many affected file identities to revalidate safely".into());
        }
    }
    Ok(())
}

fn remove_tree(
    db: &Connection,
    work: &mut ScanWork<'_, '_>,
    relative: &Path,
    refresh: &mut BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<()> {
    let root = find_directory(db, work.sink.scope, relative)?
        .ok_or("Removed directory was not indexed")?;
    if root.files != 0 {
        remember_tree_aliases(db, work.sink.scope, relative, refresh, cancel)?;
    }
    let relative = relative_name(relative)?;
    // A binary range over the separator-delimited prefix selects descendants
    // without matching adjacent directory names or SQL wildcard characters.
    let first = format!("{relative}\\");
    let last = format!("{relative}]");
    let removed = db.execute(
        "DELETE FROM directory WHERE scope=? AND relative>=? AND relative<?",
        params![work.sink.scope, first, last],
    )?;
    db.execute(
        "DELETE FROM directory WHERE id=? AND scope=?",
        params![root.id, work.sink.scope],
    )?;
    work.dirs -= i64::try_from(removed)? + 1;
    work.files -= root.files;
    Ok(())
}

fn insert_child(
    db: &Connection,
    work: &mut ScanWork<'_, '_>,
    parent: i64,
    root: &Path,
    relative: &Path,
    item: windows::Observation,
    refresh: &mut BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<Totals> {
    if work.files + work.dirs >= MAX_ENTRIES {
        return Err("The indexed scope reached its entry limit".into());
    }
    let totals = if item.directory {
        let mut path = root.join(relative);
        let mut child = relative_name(relative)?.to_string();
        let depth = relative.components().count();
        if path
            .as_os_str()
            .eq_ignore_ascii_case(work.store.as_os_str())
            || depth > MAX_DEPTH
        {
            work.skipped += 1;
            return Ok(Totals::default());
        }
        let handle = windows::open_directory(&path)?;
        if let Some(identity) = &item.identity {
            if &windows::physical_file_id(local_files::object_identity(&handle)?).1 != identity {
                return Err("A directory was replaced during reconciliation".into());
            }
        }
        let totals = work.scan_directory(&mut path, &mut child, handle, depth)?;
        if totals.files != 0 {
            remember_tree_aliases(db, work.sink.scope, relative, refresh, cancel)?;
        }
        totals
    } else {
        work.files += 1;
        if item.size.is_none() {
            work.skipped += 1;
        }
        Totals {
            files: 1,
            logical: item.size.unwrap_or(0),
        }
    };
    work.insert(parent, item, None)?;
    Ok(totals)
}

fn observe_parent(
    pinned: &local_files::Directory,
    cancel: &AtomicBool,
) -> Result<Vec<windows::Observation>> {
    let path = &pinned.path;
    let mut reader = windows::Entries::new(pinned.index_handle()?.try_clone()?);
    let mut entries = Vec::new();
    let mut names = BTreeSet::new();
    while let Some(observation) = reader.next(path)? {
        check_cancel(cancel)?;
        let windows::Child::Entry(observed) = observation else {
            // Recover via the full scoped enumerator, which owns skip accounting.
            return Err("An affected directory contains an excluded or unavailable entry".into());
        };
        if entries.len() >= MAX_DIRECT_ENTRIES || !names.insert(observed.name.clone()) {
            return Err(
                "Directory exceeds bounded reconciliation or contains ambiguous names".into(),
            );
        }
        entries.push(observed);
    }
    Ok(entries)
}

fn update_directory(
    db: &Connection,
    work: &mut ScanWork<'_, '_>,
    root: &Path,
    relative: &Path,
    current: &DirectoryRow,
    rebuild: &BTreeSet<PathBuf>,
    refresh: &mut BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<()> {
    // Retain every ancestor pin while applying observations, including
    // opening newly reported children. Validate the existing directory ID
    // before treating this path as the same indexed parent.
    let pinned = windows::scope(&root.join(relative))?;
    if let Some((parent, name)) = relative.parent().zip(relative.file_name()) {
        let parent =
            find_directory(db, work.sink.scope, parent)?.ok_or("Indexed ancestor unavailable")?;
        let expected: Option<String> = db.query_row(
            "SELECT file_id FROM entry WHERE scope=? AND parent=? AND name=? AND is_directory",
            params![
                work.sink.scope,
                parent.id,
                name.to_str().ok_or("Invalid parent name")?
            ],
            |row| row.get(0),
        )?;
        let actual = local_files::object_identity(pinned.index_handle()?)
            .ok()
            .map(windows::physical_file_id);
        if expected.is_none() || actual.as_ref().map(|(_, file)| file) != expected.as_ref() {
            return Err("The indexed parent changed before reconciliation".into());
        }
    }
    let observations = observe_parent(&pinned, cancel)?;
    let mut prior = prior_children(db, work.sink.scope, current.id)?;
    let mut totals = Totals::default();
    for observed in observations {
        check_cancel(cancel)?;
        let child_path = relative.join(&observed.name);
        match prior.remove(&observed.name) {
            Some((id, old))
                if old.directory
                    && observed.directory
                    && old.identity.is_some()
                    && old.identity == observed.identity
                    && !rebuild.contains(&child_path) =>
            {
                let child = find_directory(db, work.sink.scope, &child_path)?
                    .ok_or("Indexed child missing")?;
                if old != observed {
                    db.execute(
                        "DELETE FROM entry WHERE id=? AND scope=?",
                        params![id, work.sink.scope],
                    )?;
                    work.insert(current.id, observed, None)?;
                }
                totals.add(Totals {
                    files: child.files,
                    logical: child.logical,
                })?;
            }
            Some((_, old)) if !old.directory && old == observed => {
                totals.add(Totals {
                    files: 1,
                    logical: old.size.unwrap_or(0),
                })?;
            }
            old => {
                if let Some((id, record)) = old {
                    remove_child(db, work, &child_path, id, record.directory, refresh, cancel)?;
                }
                totals.add(insert_child(
                    db,
                    work,
                    current.id,
                    root,
                    &child_path,
                    observed,
                    refresh,
                    cancel,
                )?)?;
            }
        }
    }
    for (name, (id, old)) in prior {
        check_cancel(cancel)?;
        remove_child(
            db,
            work,
            &relative.join(name),
            id,
            old.directory,
            refresh,
            cancel,
        )?;
    }
    let files_delta = totals.files - current.files;
    let logical_delta = totals.logical - current.logical;
    change_totals(db, work.sink.scope, relative, files_delta, logical_delta)
}

fn change_totals(
    db: &Connection,
    scope: i64,
    relative: &Path,
    files: i64,
    logical: i64,
) -> Result<()> {
    if files != 0 || logical != 0 {
        for parent in relative.ancestors() {
            if db.execute(
                "UPDATE directory SET files=files+?,logical=logical+?
                 WHERE scope=? AND relative=? AND files+?>=0 AND logical+?>=0",
                params![
                    files,
                    logical,
                    scope,
                    relative_name(parent)?,
                    files,
                    logical
                ],
            )? != 1
            {
                return Err("An ancestor changed during storage reconciliation".into());
            }
        }
    }
    Ok(())
}

fn remove_child(
    db: &Connection,
    work: &mut ScanWork<'_, '_>,
    path: &Path,
    id: i64,
    directory: bool,
    refresh: &mut BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<()> {
    if directory {
        remove_tree(db, work, path, refresh, cancel)?;
    } else {
        work.files -= 1;
    }
    db.execute(
        "DELETE FROM entry WHERE id=? AND scope=?",
        params![id, work.sink.scope],
    )?;
    Ok(())
}

#[cfg(test)]
mod sql_tests {
    use super::*;
    #[test]
    fn subtree_alias_selection_respects_descendants_scope_and_separator_boundary() {
        let db=Connection::open_in_memory().unwrap();db.execute_batch(SCHEMA).unwrap();
        for scope in [1,2]{db.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(?,?,1,0,0,0,'complete',1,0,0)",params![scope,format!("root{scope}")]).unwrap();}
        let dirs=[(1,1,"x"),(2,1,"x\\nested"),(3,1,"x-other"),(4,1,"outside"),(5,2,"x")];
        for (id,scope,path) in dirs{db.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(?,?,?,?)",params![id,scope,path,path]).unwrap();}
        let files=[(1,1,"root-alias"),(2,1,"root-alias"),(2,1,"descendant"),(4,1,"descendant"),(3,1,"adjacent"),(4,1,"adjacent"),(1,1,"lonely"),(5,2,"lonely"),(1,1,"single")];
        for (i,(dir,scope,id)) in files.into_iter().enumerate(){db.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id) VALUES(?,?,?,?,'BIN',0,0,?)",params![scope,dir,format!("f{i}"),format!("F{i}"),id]).unwrap();}
        let mut refresh=BTreeSet::from(["previous-direct".to_owned()]);remember_tree_aliases(&db,1,Path::new("x"),&mut refresh,&AtomicBool::new(false)).unwrap();
        assert_eq!(refresh,BTreeSet::from(["root-alias".to_owned(),"descendant".to_owned(),"previous-direct".to_owned()]));
    }
    #[test]
    fn alias_identity_budget_refuses_without_unbounded_refresh() {
        let db=Connection::open_in_memory().unwrap();db.execute_batch(SCHEMA).unwrap();db.execute_batch("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'root',1,0,0,0,'complete',1,0,0); INSERT INTO directory(id,scope,relative,path_key) VALUES(1,1,'x','x'),(2,1,'outside','outside');").unwrap();
        let count=(MAX_BATCH_EVENTS+1) as i64;
        db.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id) SELECT 1,1,printf('a%d',i),printf('A%d',i),'BIN',0,0,printf('id%d',i) FROM n",[count]).unwrap();
        db.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id) SELECT 1,2,printf('b%d',i),printf('B%d',i),'BIN',0,0,printf('id%d',i) FROM n",[count]).unwrap();
        let mut refresh=BTreeSet::new();assert!(remember_tree_aliases(&db,1,Path::new("x"),&mut refresh,&AtomicBool::new(false)).is_err());assert_eq!(refresh.len(),MAX_BATCH_EVENTS+1);
    }
}

#[cfg(test)]
mod optimized_only_tests {
    use super::*;
    fn tiny_db() -> Connection {
        let db=Connection::open_in_memory().unwrap();db.execute_batch(SCHEMA).unwrap();
        db.execute_batch("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'root',1,2,1,0,'complete',1,0,2); INSERT INTO directory(id,scope,relative,path_key) VALUES(1,1,'','root'); INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size) VALUES(1,1,'a','A','BIN',0,0,'id',1),(1,1,'b','B','BIN',0,0,'id',1);").unwrap();db
    }
    #[test]
    fn incremental_row_cap_rejects_before_any_file_open() {
        let db=tiny_db();let scope=load_scope(&db,1).unwrap();let token=AtomicBool::new(false);
        let mut touched=RecheckedAliases::new(&db,&scope,Path::new("no-such-fixture-root"),&token,1).unwrap();
        let error=touched.refresh_incremental(&BTreeSet::from(["id".into()])).unwrap_err();
        assert_eq!(error.to_string(),"Too many aliases to revalidate safely");assert_eq!(touched.remaining,1);
    }
    #[test]
    fn bounded_4096_identity_bindings_and_one_scope_plan_do_not_require_new_index() {
        let db=tiny_db();let scope=load_scope(&db,1).unwrap();let token=AtomicBool::new(false);
        assert_eq!(alias_entry_source(&db,1).unwrap(),"entry e NOT INDEXED");
        let mut touched=RecheckedAliases::new(&db,&scope,Path::new("no-such-fixture-root"),&token,MAX_BATCH_EVENTS).unwrap();
        let mut absent=(0..MAX_BATCH_EVENTS*2).map(|i|format!("absent-{i:04}")).collect::<BTreeSet<_>>();
        assert!(touched.refresh_incremental(&absent).is_ok());assert_eq!(touched.remaining,MAX_BATCH_EVENTS);
        absent.insert("more-than-bound".into());assert!(touched.refresh_incremental(&absent).is_err());
        drop(touched);db.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(2,'other',1,0,0,0,'complete',1,0,0)",[]).unwrap();
        assert_eq!(alias_entry_source(&db,1).unwrap(),"entry e");
    }
}

}
#[cfg(test)]
mod tests {
use super::*;
static UNIQUE:AtomicUsize=AtomicUsize::new(0);
const OLD:&[u8]=b"a";
const NEW:&[u8]=b"abcdefg";
struct Scratch(PathBuf);
impl Drop for Scratch{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
struct Fixture {scratch:Scratch,root:PathBuf,outside:PathBuf,db:Connection}
impl Fixture {
    fn new()->Self {
        let path=std::env::temp_dir().join(format!("rc-live-alias-owned-{}-{}",std::process::id(),UNIQUE.fetch_add(1,Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();let scratch=Scratch(path.clone());let root=path.join("selected");let outside=path.join("outside");
        fs::create_dir(&root).unwrap();fs::create_dir(&outside).unwrap();fs::create_dir(root.join("quiet")).unwrap();fs::write(root.join("quiet/peer.bin"),OLD).unwrap();
        let db=Connection::open(path.join("index.sqlite3")).unwrap();db.execute_batch(SCHEMA).unwrap();db.pragma_update(None,"foreign_keys",true).unwrap();db.pragma_update(None,"journal_mode","WAL").unwrap();
        db.execute_batch("CREATE TABLE monitor_preference(scope INTEGER PRIMARY KEY,mode TEXT NOT NULL); CREATE INDEX entry_parent_extension ON entry(scope,parent,extension);").unwrap();
        Self{scratch,root,outside,db}
    }
    fn snapshot(&mut self)->Scope {
        let root=&mut self.root.clone();let (volume,id)=windows::physical_file_id(local_files::object_identity(&File::open(&root).unwrap()).unwrap());
        let tx=self.db.transaction().unwrap();
        tx.execute("INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,?,?,?,1,0,0,0,'complete',1,0,0)",params![root.to_str().unwrap(),volume,id]).unwrap();
        tx.execute("INSERT INTO monitor_preference VALUES(1,'enabled')",[]).unwrap();
        let c=AtomicBool::new(false);
        let scan=scan_walk::run(root,File::open(&root).unwrap(),&self.scratch.0.join("private"),&c,&mut SqlScan::new(&tx,1).unwrap()).unwrap();assert_eq!(scan.skipped,0);
        tx.execute("UPDATE scope SET files=?,dirs=?,logical=? WHERE id=1",params![scan.totals.files,scan.dirs,scan.totals.logical]).unwrap();
        let scope=load_scope(&tx,1).unwrap();live::refresh_snapshot_aliases(&tx,&scope,root,&c).unwrap();let scope=load_scope(&tx,1).unwrap();tx.commit().unwrap();scope
    }
    fn apply(&mut self,expected:&Scope,changes:Vec<Change>,cancel:&AtomicBool)->Result<Scope> {
        let mut parents=changes.iter().map(|c|c.path.parent().unwrap().to_path_buf()).collect::<BTreeSet<_>>();
        live::apply(&mut self.db,expected,&changes,&mut parents,&self.scratch.0.join("private"),cancel)
    }
    fn snapshot_rows(&self)->Vec<(String,String,i64,String)>{
        self.db.prepare("SELECT d.relative,e.name,e.size,e.file_id FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope WHERE e.scope=1 AND NOT e.is_directory ORDER BY d.relative,e.name").unwrap().query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
    fn dir_total(&self,path:&str)->(i64,i64){self.db.query_row("SELECT files,logical FROM directory WHERE scope=1 AND relative=?",[path],|r|Ok((r.get(0)?,r.get(1)?))).unwrap()}
    fn assert_live(&self,updated:&Scope,expected:&[(&str,&str,&[u8])]) {
        let rows=self.snapshot_rows();println!("generation={} coverage={} logical={} rows={rows:?}",updated.generation,updated.coverage,updated.logical_bytes);
        let observed=expected.iter().map(|(dir,name,bytes)|{
            let path=self.root.join(dir).join(name);let data=fs::read(&path).unwrap();assert_eq!(data,*bytes);let handle=File::open(path).unwrap();let m=handle.metadata().unwrap();(dir.to_string(),name.to_string(),m.len() as i64,windows::physical_file_id(local_files::object_identity(&handle).unwrap()).1)
        }).collect::<Vec<_>>();
        let total=observed.iter().map(|r|r.2).sum::<i64>();
        assert_eq!(rows,observed,"cached rows must match separate owned handle observations");
        assert_eq!(updated.coverage,"complete");assert_eq!(updated.files,rows.len() as i64);assert_eq!(updated.logical_bytes,total);assert_eq!(self.dir_total(""),(rows.len() as i64,total));
        for (dir,_,_,_) in &rows{let group=rows.iter().filter(|r|&r.0==dir).collect::<Vec<_>>();assert_eq!(self.dir_total(dir),(group.len() as i64,group.iter().map(|r|r.2).sum()));}
    }
    fn alias(&self,path:&Path){fs::hard_link(self.root.join("quiet/peer.bin"),path).unwrap();let peer=fs::metadata(self.root.join("quiet/peer.bin")).unwrap();let alias=fs::metadata(path).unwrap();assert_eq!((peer.dev(),peer.ino()),(alias.dev(),alias.ino()));}
}
fn hint(action:u32,path:&str)->Change{Change{action,path:PathBuf::from(path)}}
#[test]
fn directory_move_in_refreshes_existing_quiet_hardlink_peer() {
    let mut f=Fixture::new();let external=f.outside.join("incoming");fs::create_dir(&external).unwrap();f.alias(&external.join("alias.bin"));let scope=f.snapshot();assert_eq!(scope.logical_bytes,1);
    // External alias write need not cause an internal watcher event. Deliver
    // only the later directory-add hint, not a fabricated descendant event.
    fs::write(external.join("alias.bin"),NEW).unwrap();fs::rename(&external,f.root.join("incoming")).unwrap();
    let next=f.apply(&scope,vec![hint(1,"incoming")],&AtomicBool::new(false)).unwrap();assert_eq!(next.generation,scope.generation+1);
    f.assert_live(&next,&[("incoming","alias.bin",NEW),("quiet","peer.bin",NEW)]);
}
#[test]
fn directory_move_out_refreshes_surviving_hardlink_peer() {
    let mut f=Fixture::new();let departing=f.root.join("departing");fs::create_dir(&departing).unwrap();f.alias(&departing.join("alias.bin"));f.alias(&f.outside.join("external.bin"));let scope=f.snapshot();assert_eq!(scope.logical_bytes,2);
    fs::write(f.outside.join("external.bin"),NEW).unwrap();fs::rename(&departing,f.outside.join("departed")).unwrap();
    let next=f.apply(&scope,vec![hint(2,"departing")],&AtomicBool::new(false)).unwrap();assert_eq!(next.generation,scope.generation+1);
    f.assert_live(&next,&[("quiet","peer.bin",NEW)]);assert_eq!(fs::read(f.outside.join("departed/alias.bin")).unwrap(),NEW);
}
#[test]
fn reentered_same_named_directory_refreshes_quiet_peer() {
    let mut f=Fixture::new();let dir=f.root.join("roundtrip");fs::create_dir(&dir).unwrap();f.alias(&dir.join("alias.bin"));let scope=f.snapshot();assert_eq!(scope.logical_bytes,2);
    fs::rename(&dir,f.outside.join("roundtrip")).unwrap();fs::write(f.outside.join("roundtrip/alias.bin"),NEW).unwrap();fs::rename(f.outside.join("roundtrip"),&dir).unwrap();
    let next=f.apply(&scope,vec![hint(2,"roundtrip"),hint(1,"roundtrip")],&AtomicBool::new(false)).unwrap();
    f.assert_live(&next,&[("quiet","peer.bin",NEW),("roundtrip","alias.bin",NEW)]);
}
#[test]
fn direct_file_notification_still_refreshes_hardlinks() {
    let mut f=Fixture::new();let dir=f.root.join("direct");fs::create_dir(&dir).unwrap();f.alias(&dir.join("alias.bin"));let scope=f.snapshot();fs::write(dir.join("alias.bin"),NEW).unwrap();
    let next=f.apply(&scope,vec![hint(3,"direct/alias.bin")],&AtomicBool::new(false)).unwrap();f.assert_live(&next,&[("direct","alias.bin",NEW),("quiet","peer.bin",NEW)]);
}
#[test]
fn ordinary_unshared_subtree_moves_preserve_totals_and_identity() {
    let mut f=Fixture::new();let dir=f.outside.join("ordinary");fs::create_dir(&dir).unwrap();fs::write(dir.join("distinct.bin"),NEW).unwrap();let scope=f.snapshot();fs::rename(&dir,f.root.join("ordinary")).unwrap();
    let next=f.apply(&scope,vec![hint(1,"ordinary")],&AtomicBool::new(false)).unwrap();f.assert_live(&next,&[("ordinary","distinct.bin",NEW),("quiet","peer.bin",OLD)]);
    fs::rename(f.root.join("ordinary"),&dir).unwrap();let next=f.apply(&next,vec![hint(2,"ordinary")],&AtomicBool::new(false)).unwrap();f.assert_live(&next,&[("quiet","peer.bin",OLD)]);assert_eq!(fs::read(dir.join("distinct.bin")).unwrap(),NEW);
}
#[test]
fn cancelled_reconciliation_releases_transaction_preserves_generation() {
    let mut f=Fixture::new();let scope=f.snapshot();let dir=f.root.join("new");fs::create_dir(&dir).unwrap();fs::write(dir.join("other.bin"),NEW).unwrap();
    assert!(f.apply(&scope,vec![hint(1,"new")],&AtomicBool::new(true)).is_err());assert!(f.db.is_autocommit());let after=load_scope(&f.db,1).unwrap();assert_eq!(after.generation,scope.generation);assert_eq!(after.logical_bytes,scope.logical_bytes);assert_eq!(f.snapshot_rows().len(),1);assert_eq!(fs::read(dir.join("other.bin")).unwrap(),NEW);
}
#[test]
fn multiple_affected_hardlink_identities_share_one_reconciliation_budget() {
    let mut f=Fixture::new();let external=f.outside.join("incoming");fs::create_dir(&external).unwrap();f.alias(&external.join("alias.bin"));
    fs::write(f.root.join("quiet/second.bin"),OLD).unwrap();fs::hard_link(f.root.join("quiet/second.bin"),external.join("second-alias.bin")).unwrap();
    let scope=f.snapshot();assert_eq!(scope.logical_bytes,2);fs::write(external.join("alias.bin"),NEW).unwrap();fs::write(external.join("second-alias.bin"),b"abcd").unwrap();fs::rename(&external,f.root.join("incoming")).unwrap();
    let next=f.apply(&scope,vec![hint(1,"incoming")],&AtomicBool::new(false)).unwrap();f.assert_live(&next,&[("incoming","alias.bin",NEW),("incoming","second-alias.bin",b"abcd"),("quiet","peer.bin",NEW),("quiet","second.bin",b"abcd")]);
}
#[test]
fn empty_subtree_move_and_removal_do_not_change_files_or_logical_bytes() {
    let mut f=Fixture::new();let external=f.outside.join("empty");fs::create_dir(&external).unwrap();let scope=f.snapshot();fs::rename(&external,f.root.join("empty")).unwrap();let next=f.apply(&scope,vec![hint(1,"empty")],&AtomicBool::new(false)).unwrap();f.assert_live(&next,&[("quiet","peer.bin",OLD)]);assert_eq!(f.dir_total("empty"),(0,0));fs::rename(f.root.join("empty"),external).unwrap();let final_scope=f.apply(&next,vec![hint(2,"empty")],&AtomicBool::new(false)).unwrap();f.assert_live(&final_scope,&[("quiet","peer.bin",OLD)]);
}
#[test]
fn legacy_database_without_parent_index_keeps_correct_reconciliation() {
    let mut f=Fixture::new();f.db.execute_batch("DROP INDEX entry_parent_extension").unwrap();let external=f.outside.join("incoming");fs::create_dir(&external).unwrap();f.alias(&external.join("alias.bin"));let scope=f.snapshot();fs::write(external.join("alias.bin"),NEW).unwrap();fs::rename(&external,f.root.join("incoming")).unwrap();let next=f.apply(&scope,vec![hint(1,"incoming")],&AtomicBool::new(false)).unwrap();f.assert_live(&next,&[("incoming","alias.bin",NEW),("quiet","peer.bin",NEW)]);
}

}
