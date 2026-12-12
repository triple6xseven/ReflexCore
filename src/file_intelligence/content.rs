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
        && store::unique_link(file)?)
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

pub(super) fn query(input: &[u8]) -> Result<Json> {
    let request: Request = decode(input)?;
    if request.query_id <= 0 || request.scope <= 0 || request.generation <= 0 {
        return Err("Select an indexed folder for content search".into());
    }
    let terms = normalize(&request.terms)?;
    let cancel = until_input_closes();
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    let path = store::existing_path()?.ok_or("Index a folder before searching its contents")?;
    let (_store_dir, _database_pin, mut db) = store::open_read_only(&path)?;
    let stopped = Arc::clone(&cancel);
    let (scope, mut entries) = store::interruptible(
        &mut db,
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
    check_preview(&cancel, deadline)?;
    let current = selected_scope(&db, &request)?;
    if current.root_volume != scope.root_volume || current.root_file != scope.root_file {
        return Err("The selected indexed folder changed".into());
    }
    Ok(json!({
        "query_id": request.query_id, "scope": scope.id, "generation": scope.generation,
        "root": scope.root, "scanned_utc_ms": scope.scanned_utc_ms, "coverage": scope.coverage,
        "sampled": sampled, "verified": verified, "truncated": truncated, "matches": matches
    }))
}
