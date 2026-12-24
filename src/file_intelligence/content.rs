use super::*;
use ::windows::Win32 as windows_api;
use keywords::{normalize, summarize, MAX_FILES, MAX_FILE_BYTES};
use std::fs::File;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use windows_api::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        ReOpenFile, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_SHARE_READ,
    },
};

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

fn read_text(root: &local_files::Directory, entry: &Entry, relative: &str) -> Result<Vec<u8>> {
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

    // Reopen the inspected object itself. Keep both handles and the parent
    // chain held so a replaced name cannot redirect the data read.
    let handle = unsafe {
        ReOpenFile(
            HANDLE(attributes.as_raw_handle()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_READ,
            FILE_FLAG_OPEN_REPARSE_POINT,
        )
    }?;
    let file = unsafe { File::from_raw_handle(handle.0) };
    if !matches_metadata(entry, &file)? {
        return Err("Indexed file changed".into());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    (&file).take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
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

// The last SQLite read may itself take time. Do not return an otherwise
// valid result if its owner disconnected or the request expired during it.
fn confirm_scope(
    db: &Connection,
    request: &Request,
    scope: &Scope,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<()> {
    check_preview(cancel, deadline)?;
    let current = selected_scope(db, request)?;
    if current.root_volume != scope.root_volume || current.root_file != scope.root_file {
        return Err("The selected indexed folder changed".into());
    }
    check_preview(cancel, deadline)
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
    check_preview(&cancel, deadline)?;
    let root = live_scope(&scope)?;
    let truncated = entries.len() > MAX_FILES;
    entries.truncate(MAX_FILES);
    let sampled = entries.len();
    let mut verified = 0;
    let mut matches = Vec::new();
    for (entry, relative) in entries {
        check_preview(&cancel, deadline)?;
        let Ok(bytes) = read_text(&root, &entry, &relative) else {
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
    confirm_scope(&reader.db, &request, &scope, &cancel, deadline)?;
    Ok(json!({
        "query_id": request.query_id, "scope": scope.id, "generation": scope.generation,
        "root": scope.root, "scanned_utc_ms": scope.scanned_utc_ms, "coverage": scope.coverage,
        "sampled": sampled, "verified": verified, "truncated": truncated, "matches": matches
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Result<(Connection, Request)> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE scope(id INTEGER PRIMARY KEY, root TEXT, generation INTEGER, files INTEGER,
             dirs INTEGER, skipped INTEGER, coverage TEXT, scanned_ms INTEGER, elapsed_ms INTEGER,
             logical INTEGER, previous_logical INTEGER, root_volume TEXT, root_file TEXT);
             INSERT INTO scope VALUES(1,'fixture',3,1,1,0,'complete',42,0,1,NULL,'volume','file');",
        )?;
        let request = Request {
            query_id: 1,
            scope: 1,
            generation: 3,
            root: "fixture".into(),
            scanned_utc_ms: 42,
            terms: vec!["word".into()],
        };
        Ok((db, request))
    }

    #[test]
    fn final_snapshot_read_rejects_stop_arriving_inside_sql() -> Result<()> {
        let (mut db, request) = fixture()?;
        let scope = selected_scope(&db, &request)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        db.progress_handler(
            1,
            Some(move || {
                stopped.store(true, Ordering::Release);
                false
            }),
        )?;
        let result = confirm_scope(
            &db,
            &request,
            &scope,
            &cancel,
            Instant::now() + Duration::from_secs(60),
        );
        db.progress_handler(0, None::<fn() -> bool>)?;
        assert!(cancel.load(Ordering::Acquire));
        let error = result.unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::Interrupted
        );
        cancel.store(false, Ordering::Release);
        confirm_scope(
            &db,
            &request,
            &scope,
            &cancel,
            Instant::now() + Duration::from_secs(60),
        )?;
        assert!(db.is_autocommit());
        Ok(())
    }

    #[test]
    fn final_snapshot_read_rejects_expiry_inside_sql() -> Result<()> {
        let (mut db, request) = fixture()?;
        let scope = selected_scope(&db, &request)?;
        let cancel = AtomicBool::new(false);
        let visited = Arc::new(AtomicBool::new(false));
        let witness = visited.clone();
        let deadline = Instant::now() + Duration::from_secs(1);
        db.progress_handler(
            1,
            Some(move || {
                if !witness.swap(true, Ordering::AcqRel) {
                    std::thread::sleep(
                        deadline.saturating_duration_since(Instant::now())
                            + Duration::from_millis(2),
                    );
                }
                false
            }),
        )?;
        let result = confirm_scope(&db, &request, &scope, &cancel, deadline);
        db.progress_handler(0, None::<fn() -> bool>)?;
        assert!(visited.load(Ordering::Acquire));
        let error = result.unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
        assert!(db.is_autocommit());
        Ok(())
    }

    #[test]
    fn final_snapshot_identity_error_is_not_relabelled_as_late_stop() -> Result<()> {
        let (mut db, request) = fixture()?;
        let scope = selected_scope(&db, &request)?;
        db.execute("UPDATE scope SET root_file='replacement' WHERE id=1", [])?;
        let cancel = Arc::new(AtomicBool::new(false));
        let stopped = cancel.clone();
        db.progress_handler(
            1,
            Some(move || {
                stopped.store(true, Ordering::Release);
                false
            }),
        )?;
        let result = confirm_scope(
            &db,
            &request,
            &scope,
            &cancel,
            Instant::now() + Duration::from_secs(60),
        );
        db.progress_handler(0, None::<fn() -> bool>)?;
        assert!(cancel.load(Ordering::Acquire));
        assert_eq!(
            result.unwrap_err().to_string(),
            "The selected indexed folder changed"
        );
        assert_eq!(
            selected_scope(&db, &request)?.root_file.as_deref(),
            Some("replacement")
        );
        Ok(())
    }
}
