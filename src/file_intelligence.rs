mod agent;
mod content;
mod delta;
mod explorer;
mod framed_session;
mod keywords;
mod live;
mod notifications;
mod scan_walk;
mod search_contract;
mod search_session;
mod store;
mod windows;

use crate::{local_files, skill_registry::Operation, Result};
use framed_session::{QUERY_TIMEOUT as PREVIEW_TIMEOUT, RESPONSE_LIMIT as MAX_PREVIEW_BYTES};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row, TransactionBehavior};
use scan_walk::{extension, Totals, MAX_DEPTH, MAX_ENTRIES};
use search_contract::{Search, SearchPreview, MAX_PAGE};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::io::{self, BufRead, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_SCOPES: i64 = 24;
const REMOVE_TIMEOUT: Duration = Duration::from_secs(18);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    root: PathBuf,
}

impl Scan {
    fn pin(self) -> Result<local_files::Directory> {
        windows::scope(&self.root)
            .map_err(|_| "Select an accessible ordinary folder on a local fixed drive".into())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeRequest {
    scope: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remove {
    scope: i64,
    #[serde(default)]
    cancel_on_disconnect: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inspect {
    scope: i64,
    generation: i64,
    id: i64,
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

// Only SQLite's actual interrupted operation is translated into a
// cooperative Stop/deadline result. A simultaneous disconnect must not
// hide an unrelated storage/schema/rollback failure.
fn index_interrupt<T>(result: Result<T>, reason: Option<&'static str>) -> Result<T> {
    match (result, reason) {
        (Err(error), Some(reason))
            if matches!(
                error.downcast_ref::<rusqlite::Error>(),
                Some(rusqlite::Error::SqliteFailure(code, _))
                    if code.code == rusqlite::ErrorCode::OperationInterrupted
            ) =>
        {
            Err(reason.into())
        }
        (result, _) => result,
    }
}

fn scan(
    db: &mut Connection,
    pinned: local_files::Directory,
    store_dir: &Path,
    cancel: &Arc<AtomicBool>,
    monitor: Option<&Scope>,
) -> Result<Scope> {
    let stopped = Arc::clone(cancel);
    let result = store::interruptible(
        db,
        move || stopped.load(Ordering::Acquire),
        |db| scan_snapshot(db, pinned, store_dir, cancel, monitor),
    );
    index_interrupt(
        result,
        cancel.load(Ordering::Acquire).then_some("File indexing cancelled"),
    )
}

fn scan_snapshot(
    db: &mut Connection,
    pinned: local_files::Directory,
    store_dir: &Path,
    cancel: &AtomicBool,
    monitor: Option<&Scope>,
) -> Result<Scope> {
    let started = Instant::now();
    let mut root = windows::canonical_scope(&pinned)?;
    if root
        .ancestors()
        .any(|path| path.as_os_str().eq_ignore_ascii_case(store_dir.as_os_str()))
    {
        return Err("The private index storage cannot be selected as a source".into());
    }
    let root_label = root.to_str().ok_or("Unsupported scope path")?.to_owned();
    let handle = pinned.index_handle()?;
    let (volume, root_file) = local_files::object_identity(handle)
        .ok()
        .map(windows::physical_file_id)
        .map_or((None, None), |(volume, id)| (Some(volume), Some(id)));
    store::enable_writer(db)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let old = tx
        .query_row(&format!("{SCOPES} WHERE root=?"), [&root_label], scope_row)
        .optional()?;
    if let Some(expected) = monitor {
        if old.as_ref().is_none_or(|current| current.id != expected.id)
            || volume.is_none()
            || volume != expected.root_volume
            || root_file != expected.root_file
            || live::preference(&tx, expected.id)? != live::Preference::Enabled
        {
            return Err("Monitoring authorization or root identity changed".into());
        }
    } else if let Some(current) = &old {
        let preference = live::preference(&tx, current.id)?;
        if preference == live::Preference::Enabled
            || (preference == live::Preference::Paused
                && (current.root_volume != volume || current.root_file != root_file))
        {
            return Err("Stop live monitoring before replacing this indexed scope".into());
        }
    }
    let generation = match &old {
        Some(prior) => prior
            .generation
            .checked_add(1)
            .ok_or("Index generation overflow")?,
        None => 1,
    };
    let scope = if let Some(ref prior) = old {
        store::prepare_scope_maintenance(&tx)?;
        tx.execute("DELETE FROM directory WHERE scope=?", [prior.id])?;
        prior.id
    } else {
        let count: i64 = tx.query_row("SELECT count(*) FROM scope", [], |r| r.get(0))?;
        if count >= MAX_SCOPES {
            return Err("Remove an indexed scope before adding another".into());
        }
        tx.execute(
            "INSERT INTO scope(root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical)
             VALUES(?,0,0,0,0,'partial',0,0,0)",
            [&root_label],
        )?;
        tx.last_insert_rowid()
    };
    let scan_walk::ScanSummary {
        totals,
        dirs,
        skipped,
    } = scan_walk::run(
        &mut root,
        handle.try_clone()?,
        store_dir,
        cancel,
        &mut SqlScan::new(&tx, scope)?,
    )?;
    let coverage = if skipped == 0 { "complete" } else { "partial" };
    let witness_time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    let previous = old
        .as_ref()
        .filter(|prior| {
            coverage == "complete"
                && prior.coverage == "complete"
                && root_file.is_some()
                && volume.is_some()
                && prior.root_volume == volume
                && prior.root_file == root_file
        })
        .map(|prior| prior.logical_bytes);
    tx.execute(
        "UPDATE scope SET root_volume=?,root_file=?,generation=?,files=?,dirs=?,skipped=?,coverage=?,
         scanned_ms=?,elapsed_ms=?,logical=?,previous_logical=? WHERE id=?",
        params![volume, root_file, generation, totals.files, dirs, skipped, coverage, witness_time,
            started.elapsed().as_millis() as i64, totals.logical, previous, scope],
    )?;
    if monitor.is_some() {
        let current = load_scope(&tx, scope)?;
        live::refresh_snapshot_aliases(&tx, &current, &root, cancel)?;
    }
    if cancel.load(Ordering::Acquire) {
        return Err("File indexing cancelled".into());
    }
    store::prepare_parent_search(&tx)?;
    if old.is_none() {
        store::prepare_scope_maintenance(&tx)?;
    }
    let mut published = load_scope(&tx, scope)?;
    published.monitoring = live::preference(&tx, scope)?;
    if cancel.load(Ordering::Acquire) {
        return Err("File indexing cancelled".into());
    }
    tx.commit()?;
    Ok(published)
}

fn remove_scope(db: &mut Connection, request: Remove) -> Result<bool> {
    let deadline = Instant::now() + REMOVE_TIMEOUT;
    // The Studio owner keeps its input open. Standalone callers can still
    // submit a request through a pipe that closes immediately after writing.
    let cancel = if request.cancel_on_disconnect {
        until_input_closes()
    } else {
        Arc::new(AtomicBool::new(false))
    };
    store::enable_writer(db)?;
    let stopped = Arc::clone(&cancel);
    let removal = store::interruptible(
        db,
        move || stopped.load(Ordering::Acquire) || Instant::now() >= deadline,
        |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM scope WHERE id=?)",
                [request.scope],
                |row| row.get(0),
            )?;
            if !exists {
                return Ok(false);
            }
            store::prepare_scope_maintenance(&tx)?;
            let removed = tx.execute("DELETE FROM scope WHERE id=?", [request.scope])? == 1;
            if cancel.load(Ordering::Acquire) {
                return Err("Index scope removal cancelled".into());
            }
            if Instant::now() >= deadline {
                return Err("Index scope removal exceeded its time limit".into());
            }
            tx.commit()?;
            Ok(removed)
        },
    );
    let reason = if cancel.load(Ordering::Acquire) {
        Some("Index scope removal cancelled")
    } else if Instant::now() >= deadline {
        Some("Index scope removal exceeded its time limit")
    } else {
        None
    };
    index_interrupt(removal, reason)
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

fn search(db: &mut Connection, query: Search) -> Result<Json> {
    search_page(db, query, None)
}

#[derive(Debug, PartialEq, Eq)]
enum CountPlan {
    Default,
    Empty,
    Parent,
}

fn path_count_plan(
    db: &Connection,
    scope: i64,
    path: &str,
    extension: &str,
    min_size: i64,
    max_size: i64,
) -> Result<CountPlan> {
    const PROBE_LIMIT: i64 = 8_193;
    // Keep the existing size plan when its covering range is already small.
    // Probe only indexed columns and stop after the bounded prefix.
    let sizes: i64 = db.query_row(
        "SELECT count(*) FROM (
            SELECT 1 FROM entry INDEXED BY entry_size
            WHERE scope=?1 AND size>=?2 AND size<=?3 LIMIT ?4
        )",
        params![scope, min_size, max_size, PROBE_LIMIT],
        |row| row.get(0),
    )?;
    if sizes < PROBE_LIMIT {
        return Ok(CountPlan::Default);
    }

    // Visit directories first. The equalities admit only matching parent
    // and extension keys, without materializing a broad set of entries.
    let parents: i64 = db.query_row(
        "SELECT count(*) FROM (
            SELECT 1 FROM directory d INDEXED BY directory_scope
            CROSS JOIN entry e INDEXED BY entry_parent_extension
            ON e.scope=?1 AND e.parent=d.id AND e.extension=?2
            WHERE d.scope=?1 AND instr(d.path_key,?3)>0 LIMIT ?4
        )",
        params![scope, extension, path, PROBE_LIMIT],
        |row| row.get(0),
    )?;
    Ok(if parents == 0 {
        CountPlan::Empty
    } else if parents < PROBE_LIMIT {
        CountPlan::Parent
    } else {
        CountPlan::Default
    })
}

#[cfg(test)]
#[test]
fn stop_or_deadline_does_not_hide_unrelated_index_sql_failure() -> Result<()> {
    let db = Connection::open_in_memory()?;
    for reason in [
        "File indexing cancelled",
        "Index scope removal cancelled",
        "Index scope removal exceeded its time limit",
    ] {
        // Simulate the marker changing after a genuine failure has already
        // returned. No timing race, no access to the user's real index.
        let error = db.execute("INSERT INTO missing VALUES (1)", []).unwrap_err();
        let original = error.to_string();
        let observed = index_interrupt::<usize>(Err(error.into()), Some(reason)).unwrap_err();
        assert!(observed.is::<rusqlite::Error>());
        assert_eq!(observed.to_string(), original);

        // A late marker must not misreport a successfully committed result.
        assert!(index_interrupt(Ok(true), Some(reason))?);
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn only_witnessed_sqlite_interrupt_is_translated_to_index_stop_or_timeout() -> Result<()> {
    let mut db = Connection::open_in_memory()?;
    for reason in [
        None,
        Some("File indexing cancelled"),
        Some("Index scope removal cancelled"),
        Some("Index scope removal exceeded its time limit"),
    ] {
        // Use the real store progress handler rather than manufacturing a
        // SQLite code. No write or filesystem traversal is needed.
        let result = store::interruptible(&mut db, || true, |db| {
            Ok(db.query_row(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4096)
                 SELECT sum(i) FROM n",
                [],
                |row| row.get::<_, i64>(0),
            )?)
        });
        let error = index_interrupt(result, reason).unwrap_err();
        match reason {
            Some(expected) => assert_eq!(error.to_string(), expected),
            None => assert!(matches!(
                error.downcast_ref::<rusqlite::Error>(),
                Some(rusqlite::Error::SqliteFailure(code, _))
                    if code.code == rusqlite::ErrorCode::OperationInterrupted
            )),
        }
        assert!(db.is_autocommit());
        assert_eq!(db.query_row("SELECT 1", [], |row| row.get::<_, i64>(0))?, 1);
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn preview_count_plan_uses_only_proven_candidate_domains() -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE directory(id INTEGER PRIMARY KEY, scope INTEGER, path_key TEXT);
         CREATE TABLE entry(id INTEGER PRIMARY KEY, scope INTEGER, parent INTEGER, extension TEXT, size INTEGER);
         CREATE INDEX directory_scope ON directory(scope);
         CREATE INDEX entry_parent_extension ON entry(scope,parent,extension);
         CREATE INDEX entry_size ON entry(scope,size DESC,id);",
    )?;
    db.execute_batch(
        "INSERT INTO directory VALUES (1,1,'ROOT WIDE'),(2,1,'ROOT NARROW'),(3,2,'OTHER');
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<12000)
         INSERT INTO entry(scope,parent,extension,size) SELECT 1,1,'PDF',i FROM n;
         INSERT INTO entry(scope,parent,extension,size) VALUES (1,2,'PDF',33),(1,2,'PDF',NULL),(1,2,'TXT',44),(2,3,'PDF',33);",
    )?;
    for (path, extension, min, max, expected) in [
        ("NARROW", "PDF", 0, i64::MAX, CountPlan::Parent),
        ("ROOT", "PDF", 0, i64::MAX, CountPlan::Default),
        ("ROOT", "PDF", 10, 10, CountPlan::Default),
        ("ABSENT", "PDF", 0, i64::MAX, CountPlan::Empty),
        ("NARROW", "ZIP", 0, i64::MAX, CountPlan::Empty),
        ("NARROW", "PDF", 0, 0, CountPlan::Default),
    ] {
        assert_eq!(
            path_count_plan(&db, 1, path, extension, min, max)?,
            expected
        );
    }
    Ok(())
}

fn search_page(
    db: &mut Connection,
    query: Search,
    mut preview: Option<&mut dyn FnMut(Json) -> Result<()>>,
) -> Result<Json> {
    let start = Instant::now();
    let tx = db.transaction()?;
    let scope = load_scope(&tx, query.scope)?;
    if query
        .generation
        .is_some_and(|generation| generation != scope.generation)
    {
        return Err("Snapshot changed; refresh the results".into());
    }
    let (offset, size) = query.page()?;
    let mut clauses = vec![BASE_ENTRY];
    let mut values = vec![Value::Integer(scope.id)];
    let mut filter = |clause, data| {
        clauses.push(clause);
        values.push(data);
    };
    query.validate_text()?;
    let indexed_path = query.extension.is_some()
        && query.path.as_ref().is_some_and(|path| !path.is_empty())
        && store::has_parent_search(&tx)?;
    let count_probe = if preview.is_some()
        && indexed_path
        && (0..=4_096).contains(&scope.dirs)
        && (query.min_bytes.is_some() || query.max_bytes.is_some())
        && !(query.exact == Some(true) && query.name.as_ref().is_some_and(|name| !name.is_empty()))
    {
        query
            .path
            .as_ref()
            .zip(query.extension.as_ref())
            .map(|(path, extension)| {
                (
                    windows::fold(&path.replace('/', r"\")),
                    windows::fold(extension.strip_prefix('.').unwrap_or(extension)),
                    query.min_bytes.unwrap_or(i64::MIN),
                    query.max_bytes.unwrap_or(i64::MAX),
                )
            })
    } else {
        None
    };
    if let Some(name) = query.name.as_deref().filter(|name| !name.is_empty()) {
        filter(
            if query.exact == Some(true) {
                "e.name_key=?"
            } else {
                "instr(e.name_key,?)>0"
            },
            Value::Text(windows::fold(name)),
        );
    }
    if let Some(ext) = query.extension.as_deref() {
        filter(
            "e.extension=?",
            Value::Text(windows::fold(ext.strip_prefix('.').unwrap_or(ext))),
        );
    }
    if let Some(kind) = query.kind.as_deref() {
        let is_dir = match kind {
            "file" => 0,
            "directory" => 1,
            _ => return Err("Unsupported file type filter".into()),
        };
        filter("e.is_directory=?", Value::Integer(is_dir));
    }
    if let Some(path) = query.path.as_deref().filter(|path| !path.is_empty()) {
        filter(
            if indexed_path {
                // Parameter 1 is the selected scope for both tables.
                "e.parent IN (SELECT id FROM directory WHERE scope=?1 AND instr(path_key,?)>0)"
            } else {
                "instr(d.path_key,?)>0"
            },
            Value::Text(windows::fold(&path.replace('/', "\\"))),
        );
    }
    query.validate_ranges()?;
    for (clause, value) in [
        ("e.size>=?", query.min_bytes),
        ("e.size<=?", query.max_bytes),
        ("e.created>=?", query.created_after_ms),
        ("e.created<=?", query.created_before_ms),
        ("e.modified>=?", query.modified_after_ms),
        ("e.modified<=?", query.modified_before_ms),
    ] {
        if let Some(value) = value {
            filter(clause, Value::Integer(value));
        }
    }
    let direction = if query.descending == Some(true) {
        "DESC"
    } else {
        "ASC"
    };
    let sort = match query.sort.as_deref().unwrap_or("name") {
        "name" => format!("e.name_key {direction}"),
        "size" => format!("e.size {direction} NULLS LAST"),
        "modified" => format!("e.modified {direction} NULLS LAST"),
        "created" => format!("e.created {direction} NULLS LAST"),
        "path" => format!("d.path_key {direction},e.name_key {direction}"),
        _ => return Err("Unsupported file search sort".into()),
    };
    let predicate = clauses.join(" AND ");
    // Only the fallback path predicate needs the directory projection join.
    let count_tables = if predicate.contains("d.path_key") {
        ENTRY_TABLES
    } else {
        "FROM entry e"
    };
    let count = || -> Result<i64> {
        let plan = match &count_probe {
            Some((path, extension, min_size, max_size)) => {
                path_count_plan(&tx, scope.id, path, extension, *min_size, *max_size)?
            }
            None => CountPlan::Default,
        };
        let tables = match plan {
            CountPlan::Default => count_tables,
            CountPlan::Empty => return Ok(0),
            CountPlan::Parent => "FROM entry e INDEXED BY entry_parent_extension",
        };
        Ok(tx.query_row(
            &format!("SELECT count(*) {tables} WHERE {predicate}"),
            params_from_iter(values.iter()),
            |row| row.get::<_, i64>(0),
        )?)
    };
    let legacy_total = preview.is_none().then(count).transpose()?;
    let range = [
        Value::Integer(i64::from(size)),
        Value::Integer(i64::from(offset)),
    ];
    let data = {
        let mut stmt = tx.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} {ENTRY_TABLES} WHERE {predicate}
            ORDER BY {sort},e.id {direction} LIMIT ? OFFSET ?"
        ))?;
        let results = stmt.query_map(params_from_iter(values.iter().chain(&range)), |row| {
            entry_row(row, &scope)
        })?;
        results.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let page_elapsed = start.elapsed().as_secs_f64() * 1000.0;
    if let Some(publish) = preview.as_mut() {
        publish(json!({
            "phase":"first_page", "scope":scope.id, "generation":scope.generation,
            "offset":offset, "limit":size, "rows":data, "elapsed_ms":page_elapsed,
            "freshness":"cached"
        }))?;
    }
    let count_start = Instant::now();
    let total = legacy_total.map_or_else(count, Ok)?;
    let count_elapsed = count_start.elapsed().as_secs_f64() * 1000.0;
    let mut response = json!({
        "scope": scope.id, "generation": scope.generation, "rows":data, "total":total,
        "elapsed_ms": start.elapsed().as_secs_f64()*1000.0, "freshness":"cached"
    });
    if preview.is_some() {
        response["offset"] = offset.into();
        response["limit"] = size.into();
        response["page_elapsed_ms"] = page_elapsed.into();
        response["count_elapsed_ms"] = count_elapsed.into();
    }
    Ok(response)
}

fn decode_preview(input: &[u8]) -> Result<SearchPreview> {
    let request: SearchPreview = decode(input)?;
    request.pinned_generation()?;
    Ok(request)
}

fn preview_search(db: &mut Connection, input: &[u8]) -> Result<Json> {
    let request = decode_preview(input)?;
    let cancel = until_input_closes();
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    search_preview_request(db, request, &cancel, deadline, &mut |page| {
        publish_first_page(page, &cancel, deadline)
    })
}

fn search_preview_request(
    db: &mut Connection,
    SearchPreview { query_id, query }: SearchPreview,
    cancel: &Arc<AtomicBool>,
    deadline: Instant,
    publish: &mut dyn FnMut(Json) -> Result<()>,
) -> Result<Json> {
    let interrupted = {
        let cancel = cancel.clone();
        move || cancel.load(Ordering::Acquire) || Instant::now() >= deadline
    };
    let result = search_with_cancellation(db, query, interrupted, &mut |mut page: Json| {
        page["query_id"] = query_id.into();
        publish(page)
    });
    check_preview(cancel, deadline)?;
    let mut page = result?;
    page["query_id"] = query_id.into();
    Ok(page)
}

fn search_with_cancellation(
    db: &mut Connection,
    query: Search,
    interrupted: impl FnMut() -> bool + Send + 'static,
    publish: &mut dyn FnMut(Json) -> Result<()>,
) -> Result<Json> {
    store::interruptible(db, interrupted, |db| search_page(db, query, Some(publish)))
}

fn check_preview(cancel: &AtomicBool, deadline: Instant) -> Result<()> {
    Ok(framed_session::check(cancel, deadline)?)
}

fn publish_first_page(page: Json, cancel: &AtomicBool, deadline: Instant) -> Result<()> {
    check_preview(cancel, deadline)?;
    let bytes = serde_json::to_vec(&page)?;
    if bytes.len() >= MAX_PREVIEW_BYTES {
        // The terminal response remains available within the existing transport limit.
        return Ok(());
    }
    write_search_message(bytes, cancel, deadline)
}

fn write_search_message(bytes: Vec<u8>, cancel: &AtomicBool, deadline: Instant) -> Result<()> {
    let (done, completion) = mpsc::sync_channel(1);
    // A caller can stop reading mid-frame. Keep any blocked pipe write off
    // the SQLite owner so EOF or the deadline can release the snapshot.
    std::thread::Builder::new().spawn(move || {
        let mut output = io::stderr().lock();
        let result = output
            .write_all(&bytes)
            .and_then(|()| output.write_all(b"\n"));
        let _ = done.send(result.and_then(|()| output.flush()));
    })?;
    loop {
        check_preview(cancel, deadline)?;
        match completion.recv_timeout(Duration::from_millis(25)) {
            Ok(result) => return Ok(result?),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("File search preview delivery failed".into());
            }
        }
    }
}

// Reuse the same local-folder checks for explicitly
// selected Batch inputs and outputs, without opening the metadata index.
pub(crate) fn batch_folder(path: &Path) -> io::Result<local_files::Directory> {
    windows::scope(path)
}

fn live_scope(scope: &Scope) -> Result<local_files::Directory> {
    let root = windows::scope(Path::new(&scope.root))
        .map_err(|_| "Indexed scope is unavailable; refresh it")?;
    let ids = local_files::object_identity(root.index_handle()?)
        .ok()
        .map(windows::physical_file_id);
    if let (Some(expected_volume), Some(expected_root)) = (&scope.root_volume, &scope.root_file) {
        if !ids.is_some_and(|(volume, id)| &volume == expected_volume && &id == expected_root) {
            return Err("The indexed folder was replaced or the volume changed; refresh it".into());
        }
    }
    Ok(root)
}

fn index_parent(
    root: &local_files::Directory,
    entry: &Entry,
    relative: &str,
) -> Result<local_files::Directory> {
    if !local_files::index_name(&entry.name) || windows::excluded(&entry.name)
        || Path::new(relative).components().any(|part| !matches!(
            part, Component::Normal(name) if name.to_str().is_some_and(|name| local_files::index_name(name) && !windows::excluded(name))))
    {
        return Err("Entry cannot be read within the selected scope".into());
    }
    windows::scope(&root.path.join(relative))
        .map_err(|_| "The indexed parent is unavailable; refresh its scope".into())
}

pub(crate) struct PinnedEntry {
    identified_root: bool,
    entry: Entry,
    matches_snapshot: bool,
    _root: local_files::Directory,
    parent: local_files::Directory,
    file: std::fs::File,
}

// Picking a search result is an explicit handoff. The request names the
// displayed row, but never supplies a path for the byte reader to follow.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShelfSelection {
    scope: i64,
    generation: i64,
    id: i64,
    path: String,
    volume_id: String,
    file_id: String,
    size_bytes: i64,
    created_utc_ms: i64,
    modified_utc_ms: i64,
    attributes: u32,
}

impl ShelfSelection {
    pub(crate) fn pin(&self) -> Result<PinnedEntry> {
        const STALE: &str = "Refresh the selected indexed file.";
        if self.id <= 0
            || self.scope <= 0
            || self.generation <= 0
            || self.path.encode_utf16().count() > 1024
            || self.volume_id.len() != 16
            || self.file_id.len() != 32
            || self.size_bytes < 0
            || std::env::var_os("REFLEXCORE_FILE_INTELLIGENCE_DISABLED").as_deref()
                == Some(std::ffi::OsStr::new("1"))
        {
            return Err(STALE.into());
        }
        let mut reader = store::Index::existing()?.ok_or(STALE)?;
        let selected = inspect_pinned(
            &mut reader.db,
            Inspect {
                scope: self.scope,
                generation: self.generation,
                id: self.id,
            },
            1,
        )?;
        let row = &selected.entry;
        if !selected.identified_root
            || !selected.matches_snapshot
            || row.kind != "file"
            || row.path != self.path
            || row.volume_id.as_ref() != Some(&self.volume_id)
            || row.file_id.as_ref() != Some(&self.file_id)
            || row.size_bytes != Some(self.size_bytes)
            || row.created_utc_ms != Some(self.created_utc_ms)
            || row.modified_utc_ms != Some(self.modified_utc_ms)
            || row.attributes != self.attributes
            || !local_files::ordinary_single_link(&selected.file)?
        {
            return Err(STALE.into());
        }
        Ok(selected)
    }
}

impl PinnedEntry {
    pub(crate) fn shelf_path(&self) -> &Path {
        Path::new(&self.entry.path)
    }

    pub(crate) fn matches_shelf_handles(
        &self,
        parent: &std::fs::File,
        file: &std::fs::File,
    ) -> io::Result<bool> {
        Ok(local_files::object_identity(parent)?
            == local_files::object_identity(self.parent.index_handle()?)?
            && local_files::object_identity(file)? == local_files::object_identity(&self.file)?)
    }
}

fn inspect(db: &mut Connection, request: Inspect) -> Result<Json> {
    let inspected = inspect_pinned(db, request, 3)?;
    Ok(
        json!({"entry":inspected.entry,"freshness":"fresh","matches_snapshot":inspected.matches_snapshot}),
    )
}

fn inspect_pinned(db: &mut Connection, request: Inspect, share: u32) -> Result<PinnedEntry> {
    let tx = db.transaction()?;
    let scope = load_scope(&tx, request.scope)?;
    if request.generation != scope.generation {
        return Err("Snapshot changed; refresh the results".into());
    }
    let (mut current, relative) = tx
        .query_row(
            &format!("SELECT {ENTRY_COLUMNS},d.relative {ENTRY_TABLES} WHERE e.scope=? AND e.id=?"),
            params![scope.id, request.id],
            |row| Ok((entry_row(row, &scope)?, row.get::<_, String>(10)?)),
        )
        .optional()?
        .ok_or("Indexed entry not found")?;
    let root = live_scope(&scope)?;
    let parent = index_parent(&root, &current, &relative)?;
    let file = local_files::open(&parent.path.join(&current.name), false, share)
        .map_err(|_| "The indexed file is unavailable; refresh its scope")?;
    let observation = windows::observe_handle(current.name.clone(), &file)?;
    let identity = local_files::object_identity(&file)
        .ok()
        .map(windows::physical_file_id);
    let (volume, id) = identity.map_or((None, None), |(volume, id)| (Some(volume), Some(id)));
    if (current.file_id.is_some() && current.file_id != id)
        || (current.volume_id.is_some() && current.volume_id != volume)
        || (current.kind == "directory") != observation.directory
    {
        return Err("The indexed entry was replaced; refresh its scope".into());
    }
    let matches = current.file_id.is_some()
        && current.volume_id.is_some()
        && current.size_bytes == observation.size
        && current.attributes == observation.attributes
        && current.modified_utc_ms == observation.modified
        && current.created_utc_ms == observation.created;
    current.size_bytes = observation.size;
    current.modified_utc_ms = observation.modified;
    current.created_utc_ms = observation.created;
    current.attributes = observation.attributes;
    current.file_id = id;
    current.volume_id = volume;
    Ok(PinnedEntry {
        identified_root: scope.root_volume.is_some() && scope.root_file.is_some(),
        entry: current,
        matches_snapshot: matches,
        _root: root,
        parent,
        file,
    })
}

fn storage(db: &mut Connection, id: i64) -> Result<Json> {
    let tx = db.transaction()?;
    let scope = load_scope(&tx, id)?;
    let fresh = live_scope(&scope).ok();
    let (total, free) = fresh.as_ref().map(windows::capacity).unwrap_or_default();
    let ranked = |order: &str| -> Result<Vec<Entry>> {
        let mut stmt = tx.prepare(&format!(
            "SELECT {ENTRY_COLUMNS} {ENTRY_TABLES}
            WHERE e.scope=? AND NOT e.is_directory ORDER BY {order} DESC NULLS LAST,e.id LIMIT 20"
        ))?;
        let items = stmt.query_map([scope.id], |row| entry_row(row, &scope))?;
        Ok(items.collect::<rusqlite::Result<Vec<_>>>()?)
    };
    let mut stmt = tx.prepare(
        "SELECT relative,logical,files FROM directory WHERE scope=? AND relative<>''
        ORDER BY logical DESC, id LIMIT 20",
    )?;
    let directories = stmt
        .query_map([scope.id], |row| {
            Ok(
                json!({"path":display_path(&scope.root,&row.get::<_,String>(0)?),
            "logical_bytes":row.get::<_,i64>(1)?,"files":row.get::<_,i64>(2)?}),
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut stmt = tx.prepare(
        "SELECT extension,count(*),sum(size) FROM entry WHERE scope=? AND NOT is_directory
        GROUP BY extension ORDER BY sum(size) DESC, extension LIMIT 20",
    )?;
    let types = stmt.query_map([scope.id], |row| {
        Ok(json!({"extension":row.get::<_,String>(0)?.to_lowercase(),"files":row.get::<_,i64>(1)?,
            "logical_bytes":row.get::<_,Option<i64>>(2)?}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({
        "scope": id, "generation":scope.generation, "volume_total_bytes":total,"volume_free_bytes":free,
        "indexed_logical_bytes":scope.logical_bytes,"indexed_allocated_bytes":null,
        "previous_logical_bytes":scope.previous_logical,
        "growth_bytes":scope.previous_logical.map(|previous| scope.logical_bytes-previous),
        "largest_files":ranked("e.size")?,"largest_directories":directories,"types":types,
        "recently_modified":ranked("e.modified")?,"recently_created":ranked("e.created")?
    }))
}

fn read_request() -> Result<Vec<u8>> {
    let mut wire = Vec::new();
    io::stdin()
        .lock()
        .take(65_537)
        .read_until(b'\n', &mut wire)?;
    if wire.len() > 65_536 || wire.last() != Some(&b'\n') {
        return Err("Expected one bounded JSON request followed by a newline".into());
    }
    Ok(wire)
}

fn decode<T: DeserializeOwned>(input: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(input)?)
}

fn read_skill(skill: Operation, input: &[u8]) -> Result<Json> {
    let mut reader = store::Index::required()?;
    let db = &mut reader.db;
    let mut observation = match skill {
        Operation::SearchFilesystemSnapshot => search(db, decode(input)?),
        Operation::InspectFilesystemEntry => inspect(db, decode(input)?),
        Operation::SummarizeFilesystemStorage => storage(db, decode::<ScopeRequest>(input)?.scope),
        _ => return Err("Unsupported filesystem observation skill".into()),
    }?;
    observation["schema"] = "reflexcore.files.snapshot.v1".into();
    Ok(observation)
}

fn until_input_closes() -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let closed = cancel.clone();
    std::thread::spawn(move || {
        let _ = io::stdin().read(&mut [0]);
        closed.store(true, Ordering::Release);
    });
    cancel
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    if matches!(args, [operation] if operation == "search-session") {
        return search_session::run();
    }
    if matches!(args, [operation] if operation == "content") {
        let output = content::query(&read_request()?)?;
        println!("{output}");
        return Ok(());
    }
    if matches!(args, [operation] if operation == "delta") {
        return delta::run(&read_request()?);
    }
    if let [operation] = args {
        if matches!(
            operation.as_str(),
            "agent-scopes" | "agent-search" | "agent-largest-log"
        ) {
            return agent::run(operation, &read_request()?);
        }
        if operation == "agent-reveal" {
            return explorer::run(&read_request()?);
        }
    }
    let operation =
        match args {
            [operation]
                if matches!(
                    operation.as_str(),
                    "scan"
                        | "search"
                        | "search-preview"
                        | "scopes"
                        | "storage"
                        | "inspect"
                        | "remove"
                        | "monitor"
                        | "watch"
                ) =>
            {
                operation.as_str()
            }
            _ => return Err(
                "Expected files scan, search, search-preview, search-session, scopes, inspect, storage, delta, remove, monitor, or watch"
                    .into(),
            ),
        };
    let input = read_request()?;
    let output = match operation {
        "scan" | "watch" | "monitor" | "remove" => update_index(operation, &input)?,
        "scopes" => list_scopes(&input)?,
        "search" => read_skill(Operation::SearchFilesystemSnapshot, &input)?,
        "search-preview" => match read_preview(&input) {
            Ok(page) => page,
            Err(error) => {
                // The failed caller may still be holding a full stderr pipe.
                // Do not hand its error to the main function's blocking stderr.
                let _ = write_search_message(
                    error.to_string().into_bytes(),
                    &AtomicBool::new(false),
                    Instant::now() + Duration::from_millis(200),
                );
                std::process::exit(1);
            }
        },
        "inspect" => read_skill(Operation::InspectFilesystemEntry, &input)?,
        "storage" => read_skill(Operation::SummarizeFilesystemStorage, &input)?,
        _ => unreachable!(),
    };
    println!("{output}");
    Ok(())
}

fn list_scopes(input: &[u8]) -> Result<Json> {
    let _: Empty = decode(input)?;
    let Some(mut reader) = store::Index::existing()? else {
        return Ok(json!({"scopes": [], "index_bytes": 0, "cache": "snapshot"}));
    };
    let tx = reader.db.transaction()?;
    let mut query = tx.prepare(&format!("{SCOPES} ORDER BY id"))?;
    let mut scopes = query
        .query_map([], scope_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for scope in &mut scopes {
        scope.monitoring = live::preference(&tx, scope.id)?;
    }
    drop(query);
    drop(tx);
    Ok(json!({"scopes":scopes,"index_bytes":reader.bytes(),"cache":"snapshot"}))
}

fn read_preview(input: &[u8]) -> Result<Json> {
    let mut reader = store::Index::required()?;
    preview_search(&mut reader.db, input)
}

fn update_index(operation: &str, input: &[u8]) -> Result<Json> {
    Ok(match operation {
        "scan" => {
            let request: Scan = decode(input)?;
            let pinned = request.pin()?;
            let mut index = store::Index::for_scan()?;
            serde_json::to_value(scan(
                &mut index.db,
                pinned,
                &index.root,
                &until_input_closes(),
                None,
            )?)?
        }
        "remove" => {
            let request: Remove = decode(input)?;
            let removed = match store::Index::for_update()? {
                Some(mut index) => remove_scope(&mut index.db, request)?,
                None => false,
            };
            json!({"removed": removed})
        }
        "monitor" | "watch" => {
            let mut index =
                store::Index::for_update()?.ok_or("The selected index is unavailable.")?;
            if operation == "monitor" {
                live::configure(&mut index.db, decode(input)?)?
            } else {
                let request: ScopeRequest = decode(input)?;
                live::watch(
                    &mut index.db,
                    request.scope,
                    &index.root,
                    &until_input_closes(),
                )?
            }
        }
        _ => unreachable!(),
    })
}
