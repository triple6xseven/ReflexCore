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
    cancel: &AtomicBool,
) -> Result<(BTreeSet<PathBuf>, BTreeSet<String>)> {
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
    check_cancel(cancel)?;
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
    check_cancel(cancel)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let scope = load_scope(&tx, expected.id)?;
    if scope.generation != expected.generation
        || scope.root_volume != expected.root_volume
        || scope.root_file != expected.root_file
        || preference(&tx, scope.id)? != Preference::Enabled
    {
        return Err("Snapshot or monitoring authority changed during reconciliation".into());
    }
    check_cancel(cancel)?;
    let root = live_scope(&scope)?;
    let (rebuild, refresh) = expand_events(&tx, &scope, &root.path, changes, parents, cancel)?;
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
            &tx, &mut work, &root.path, relative, &current, &rebuild, cancel,
        )?;
        reconciled.insert(relative.as_path());
    }
    let mut touched = RecheckedAliases::new(&tx, &scope, &root.path, cancel, MAX_BATCH_EVENTS)?;
    for identity in &refresh {
        touched.refresh(identity)?;
    }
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

pub(in crate::file_intelligence) fn refresh_snapshot_aliases(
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
    cancel: &AtomicBool,
) -> Result<BTreeMap<String, (i64, windows::Observation)>> {
    check_cancel(cancel)?;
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
        check_cancel(cancel)?;
        if result.len() >= MAX_DIRECT_ENTRIES
            || result.insert(item.name.clone(), (id, item)).is_some()
        {
            return Err(
                "Directory exceeds bounded reconciliation or contains ambiguous entries".into(),
            );
        }
    }
    check_cancel(cancel)?;
    Ok(result)
}

fn remove_tree(db: &Connection, work: &mut ScanWork<'_, '_>, relative: &Path) -> Result<()> {
    let root = find_directory(db, work.sink.scope, relative)?
        .ok_or("Removed directory was not indexed")?;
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
    work: &mut ScanWork<'_, '_>,
    parent: i64,
    root: &Path,
    relative: &Path,
    item: windows::Observation,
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
        work.scan_directory(&mut path, &mut child, handle, depth)?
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
    let mut prior = prior_children(db, work.sink.scope, current.id, cancel)?;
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
                    remove_child(db, work, &child_path, id, record.directory)?;
                }
                totals.add(insert_child(work, current.id, root, &child_path, observed)?)?;
            }
        }
    }
    for (name, (id, old)) in prior {
        check_cancel(cancel)?;
        remove_child(db, work, &relative.join(name), id, old.directory)?;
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
) -> Result<()> {
    if directory {
        remove_tree(db, work, path)?;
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
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn fixture() -> Result<Connection> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE directory(id INTEGER PRIMARY KEY, scope INTEGER, relative TEXT, files INTEGER, logical INTEGER);
             CREATE TABLE entry(id INTEGER PRIMARY KEY, scope INTEGER, parent INTEGER, name TEXT, is_directory INTEGER,
                size INTEGER, created INTEGER, modified INTEGER, attributes INTEGER, file_id TEXT);
             CREATE INDEX entry_parent ON entry(scope,parent,name);
             INSERT INTO directory VALUES(1,1,'',4096,4096);
             INSERT INTO entry VALUES(1,1,1,'child',1,NULL,0,0,16,'dir');
             WITH RECURSIVE n(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM n WHERE i<=4096)
             INSERT INTO entry SELECT i,1,1,printf('file%04d',i),0,1,0,0,0,NULL FROM n;",
        )?;
        Ok(db)
    }

    // Mark cancellation deterministically during actual SQLite VM work,
    // without interrupting SQL itself (the reconciliation normally has no hook).
    fn mark_cancel(
        db: &mut Connection,
        cancel: &Arc<AtomicBool>,
        interval: i32,
    ) -> Result<Arc<AtomicUsize>> {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let stop = cancel.clone();
        db.progress_handler(
            interval,
            Some(move || {
                count.fetch_add(1, Ordering::Relaxed);
                stop.store(true, Ordering::Release);
                false
            }),
        )?;
        Ok(calls)
    }

    #[test]
    fn notification_expansion_observes_stop_during_query_work() -> Result<()> {
        let mut db = fixture()?;
        let scope = Scope {
            id: 1,
            root: String::new(),
            generation: 1,
            files: 4096,
            dirs: 2,
            skipped: 0,
            coverage: "complete".into(),
            scanned_utc_ms: 0,
            elapsed_ms: 0,
            logical_bytes: 4096,
            monitoring: Preference::Enabled,
            previous_logical: None,
            root_volume: None,
            root_file: None,
        };
        let changes: Vec<_> = (0..MAX_BATCH_EVENTS)
            .map(|_| Change {
                action: 4,
                path: "child".into(),
            })
            .collect();
        let cancel = Arc::new(AtomicBool::new(false));
        let calls = mark_cancel(&mut db, &cancel, 5)?;
        let result = expand_events(
            &db,
            &scope,
            Path::new(""),
            &changes,
            &mut BTreeSet::new(),
            &cancel,
        );
        db.progress_handler(0, None::<fn() -> bool>)?;
        assert!(cancel.load(Ordering::Acquire));
        let sampled = calls.load(Ordering::Relaxed);
        eprintln!("SQLite progress callbacks: {sampled}");
        assert_eq!(
            result.err().map(|e| e.to_string()).as_deref(),
            Some("File monitoring cancelled"),
            "progress calls {sampled}"
        );
        assert!(sampled <= 20, "continued SQL work after Stop: {sampled}");
        assert!(db.is_autocommit());
        cancel.store(false, Ordering::Release);
        let (rebuild, refresh) = expand_events(
            &db,
            &scope,
            Path::new(""),
            &changes,
            &mut BTreeSet::new(),
            &cancel,
        )?;
        assert_eq!(rebuild, BTreeSet::from([PathBuf::from("child")]));
        assert!(refresh.is_empty());
        Ok(())
    }

    #[test]
    fn prior_children_observes_stop_during_row_materialization() -> Result<()> {
        let mut db = fixture()?;
        let cancel = Arc::new(AtomicBool::new(false));
        let calls = mark_cancel(&mut db, &cancel, 1_000)?;
        let tx = db.transaction()?;
        let result = prior_children(&tx, 1, 1, &cancel);
        drop(tx);
        db.progress_handler(0, None::<fn() -> bool>)?;
        assert!(cancel.load(Ordering::Acquire));
        let sampled = calls.load(Ordering::Relaxed);
        eprintln!("SQLite progress callbacks: {sampled}");
        assert_eq!(
            result.err().map(|e| e.to_string()).as_deref(),
            Some("File monitoring cancelled"),
            "progress calls {sampled}"
        );
        assert!(sampled <= 2, "continued SQL work after Stop: {sampled}");
        assert!(db.is_autocommit());
        cancel.store(false, Ordering::Release);
        let children = prior_children(&db, 1, 1, &cancel)?;
        assert_eq!(children.len(), 4097);
        assert!(children["child"].1.directory);
        assert_eq!(children["file4097"].1.size, Some(1));
        Ok(())
    }
}
