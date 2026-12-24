
use rusqlite::{params,Connection,OptionalExtension};
use std::collections::BTreeSet;
use std::path::{Path,PathBuf};
use std::sync::atomic::{AtomicBool,Ordering};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
const MAX_BATCH_EVENTS:usize=2048;
const MAX_BATCH_DIRS:usize=48;
#[derive(Clone,Copy)] enum Preference{Enabled}
struct Scope {id:i64,root:String,generation:i64,files:i64,dirs:i64,skipped:i64,coverage:String,scanned_utc_ms:i64,elapsed_ms:i64,logical_bytes:i64,monitoring:Preference,previous_logical:Option<i64>,root_volume:Option<String>,root_file:Option<String>}
struct Change {action:u32,path:PathBuf}
mod windows {
 use super::*;
 pub struct Pinned{pub path:PathBuf}
 pub struct Observation{pub directory:bool,pub identity:Option<String>}
 pub fn scope(_: &Path)->Result<Pinned>{panic!("fixture must not touch the live filesystem")}
 pub fn observe_handle(_:String,_:&())->Result<Observation>{unreachable!()}
}
mod local_files {use super::*;pub fn open(_: &Path,_:bool,_:u32)->Result<()>{unreachable!()}}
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
    cancel: &AtomicBool,
) -> Result<(BTreeSet<PathBuf>, BTreeSet<String>)> {
    check_cancel(cancel)?;
    let mut rebuild = BTreeSet::new();
    let mut refresh = BTreeSet::new();
    for change in changes {
        check_cancel(cancel)?;
        let Some((parent, name)) = change.path.parent().zip(change.path.file_name()) else {
            continue;
        };
        let Some(dir) = find_directory(db, scope.id, parent)? else {
            continue;
        };
        check_cancel(cancel)?;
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
            check_cancel(cancel)?;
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
    check_cancel(cancel)?;
    Ok((rebuild, refresh))
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        return Err("File monitoring cancelled".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn cancelled_event_expansion_stops_during_the_first_lookup() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE directory(id INTEGER PRIMARY KEY, scope INTEGER, relative TEXT,
                files INTEGER, logical INTEGER);
             CREATE TABLE entry(scope INTEGER, parent INTEGER, name TEXT,
                is_directory INTEGER, file_id TEXT);
             INSERT INTO directory VALUES(1,1,'',0,0);
             INSERT INTO entry VALUES(1,1,'child',1,NULL);",
        )?;
        let scope = Scope {
            id: 1, root: String::new(), generation: 1, files: 0, dirs: 1,
            skipped: 0, coverage: "complete".into(), scanned_utc_ms: 0,
            elapsed_ms: 0, logical_bytes: 0, monitoring: Preference::Enabled,
            previous_logical: None, root_volume: None, root_file: None,
        };
        let changes: Vec<_> = (0..MAX_BATCH_EVENTS)
            .map(|_| Change { action: 2, path: PathBuf::from("child") })
            .collect();
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        // Cancel during the first statement but do not interrupt SQLite here:
        // the event-expansion owner must see the cancellation before starting
        // another statement or probing fresh filesystem identities.
        db.progress_handler(1, Some(move || {
            count.fetch_add(1, Ordering::Relaxed);
            stopped.store(true, Ordering::Release);
            false
        }))?;
        let mut parents = BTreeSet::new();
        let result = expand_events(
            &db, &scope, Path::new("unused-fixture-root"), &changes,
            &mut parents, &cancel,
        );
        db.progress_handler(0, None::<fn() -> bool>)?;
        eprintln!("SQLite instruction hooks observed: {}", calls.load(Ordering::Relaxed));
        assert_eq!(result.unwrap_err().to_string(), "File monitoring cancelled");
        assert!(calls.load(Ordering::Relaxed) < MAX_BATCH_EVENTS);
        Ok(())
    }
}
