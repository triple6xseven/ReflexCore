use super::*;

const VERIFY_LIMIT: u32 = 5;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentSearch {
    scope: i64,
    generation: i64,
    root: String,
    scanned_utc_ms: i64,
    name: String,
    exact: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentLogSearch {
    scope: i64,
    generation: i64,
    root: String,
    scanned_utc_ms: i64,
    day_start_utc_ms: i64,
    next_day_utc_ms: i64,
}

fn selected_scope(
    db: &Connection,
    id: i64,
    generation: i64,
    root: &str,
    scanned_utc_ms: i64,
) -> Result<Scope> {
    let scope = load_scope(db, id)?;
    if scope.generation != generation
        || scope.root != root
        || scope.scanned_utc_ms != scanned_utc_ms
    {
        return Err("The selected index snapshot changed. Choose the folder again.".into());
    }
    if scope.root_volume.is_none() || scope.root_file.is_none() {
        return Err("Refresh the indexed folder before using verified Agent search.".into());
    }
    Ok(scope)
}

fn search_scope(
    db: &mut Connection,
    query: Search,
    cancel: &Arc<AtomicBool>,
    deadline: Instant,
) -> Result<Json> {
    let stopped = Arc::clone(cancel);
    let result = search_with_cancellation(
        db,
        query,
        move || stopped.load(Ordering::Acquire) || Instant::now() >= deadline,
        &mut |_| Ok(()),
    );
    check_preview(cancel, deadline)?;
    result
}

fn find(db: &mut Connection, request: AgentSearch) -> Result<Json> {
    let name = request.name.trim();
    if name.is_empty()
        || name.len() > 256
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err("Enter a file name or part of a name in the selected folder.".into());
    }
    let cancel = until_input_closes();
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    let selection = |db: &Connection| {
        selected_scope(
            db,
            request.scope,
            request.generation,
            &request.root,
            request.scanned_utc_ms,
        )
    };
    let scope = selection(db)?;
    let _root = live_scope(&scope)?;
    let query = Search {
        scope: scope.id,
        generation: Some(scope.generation),
        name: Some(name.to_owned()),
        exact: Some(request.exact),
        kind: Some("file".into()),
        limit: Some(VERIFY_LIMIT),
        ..Search::default()
    };
    let found = search_scope(db, query, &cancel, deadline)?;
    let total = found["total"]
        .as_u64()
        .ok_or("Missing indexed match count")?;
    let mut verified = Vec::new();
    let mut unconfirmed = 0;
    if total <= u64::from(VERIFY_LIMIT) {
        for row in found["rows"].as_array().ok_or("Missing indexed matches")? {
            check_preview(&cancel, deadline)?;
            let id = row["id"].as_i64().ok_or("Missing indexed entry identity")?;
            match inspect(
                db,
                Inspect {
                    scope: scope.id,
                    generation: scope.generation,
                    id,
                },
            ) {
                Ok(fresh)
                    if fresh["matches_snapshot"] == true
                        && fresh["entry"]["path"] == row["path"] =>
                {
                    verified.push(json!({
                        "id": id, "name": fresh["entry"]["name"], "path": fresh["entry"]["path"],
                        "file_id": fresh["entry"]["file_id"], "volume_id": fresh["entry"]["volume_id"]
                    }));
                }
                _ => unconfirmed += 1,
            }
        }
    }
    let final_scope = selection(db)?;
    if final_scope.root_volume != scope.root_volume || final_scope.root_file != scope.root_file {
        return Err("The selected indexed folder changed. Choose the folder again.".into());
    }
    check_preview(&cancel, deadline)?;
    Ok(json!({
        "scope": scope.id, "generation": scope.generation, "root": scope.root,
        "scanned_utc_ms": scope.scanned_utc_ms, "coverage": scope.coverage,
        "total": total, "verification_limit": VERIFY_LIMIT,
        "unconfirmed": unconfirmed, "verified": verified
    }))
}

fn largest_log(db: &mut Connection, request: AgentLogSearch) -> Result<Json> {
    let cancel = until_input_closes();
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    let day = request.day_start_utc_ms..request.next_day_utc_ms;
    if day.start < 0 || !matches!(day.end.checked_sub(day.start), Some(1..=172_800_000)) {
        return Err("Invalid local day boundaries".into());
    }
    let current_time = || -> Result<i64> {
        let milliseconds =
            i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
        if !day.contains(&milliseconds) {
            return Err("The selected day is no longer current. Search again.".into());
        }
        Ok(milliseconds)
    };
    let now = current_time()?;
    let selection = |db: &Connection| {
        selected_scope(
            db,
            request.scope,
            request.generation,
            &request.root,
            request.scanned_utc_ms,
        )
    };
    let scope = selection(db)?;
    let _root = live_scope(&scope)?;
    let reply = |state: &str, total: Option<u64>, file: Option<Entry>| {
        let file = file.map(|entry| json!({
            "id": entry.id, "path": entry.path, "file_id": entry.file_id, "volume_id": entry.volume_id,
            "size_bytes": entry.size_bytes, "modified_utc_ms": entry.modified_utc_ms
        }));
        Ok(json!({
            "scope": scope.id, "generation": scope.generation, "root": scope.root,
            "scanned_utc_ms": scope.scanned_utc_ms, "coverage": scope.coverage,
            "day_start_utc_ms": day.start, "next_day_utc_ms": day.end,
            "state": state, "total": total, "file": file
        }))
    };
    check_preview(&cancel, deadline)?;
    if scope.coverage != "complete" {
        return reply("partial", None, None);
    }
    if scope.scanned_utc_ms < day.start || scope.scanned_utc_ms > now {
        return reply("stale", None, None);
    }

    let query = Search {
        scope: scope.id,
        generation: Some(scope.generation),
        extension: Some("log".into()),
        kind: Some("file".into()),
        modified_after_ms: Some(day.start),
        modified_before_ms: Some(day.end - 1),
        sort: Some("size".into()),
        descending: Some(true),
        limit: Some(2),
        ..Search::default()
    };
    let found = search_scope(db, query, &cancel, deadline)?;
    let total = found["total"].as_u64().ok_or("Missing indexed log count")?;
    let rows = found["rows"].as_array().ok_or("Missing indexed logs")?;
    if rows.len() as u64 != total.min(2) {
        return Err("Indexed log ranking did not match its count".into());
    }
    let (state, file) = if let Some(first) = rows.first() {
        let size = first["size_bytes"]
            .as_i64()
            .ok_or("Missing indexed log size")?;
        let second = rows.get(1).map(|row| row["size_bytes"].as_i64());
        if second == Some(Some(size)) {
            ("tie", None)
        } else if second == Some(None) {
            ("unconfirmed", None)
        } else {
            let id = first["id"].as_i64().ok_or("Missing indexed log identity")?;
            match inspect_pinned(
                db,
                Inspect {
                    scope: scope.id,
                    generation: scope.generation,
                    id,
                },
                3,
            ) {
                Ok(fresh)
                    if fresh.matches_snapshot
                        && first["path"].as_str() == Some(fresh.entry.path.as_str())
                        && fresh.entry.size_bytes == Some(size)
                        && fresh.entry.modified_utc_ms.is_some_and(|modified| {
                            first["modified_utc_ms"].as_i64() == Some(modified)
                                && day.contains(&modified)
                        }) =>
                {
                    ("verified", Some(fresh))
                }
                _ => ("unconfirmed", None),
            }
        }
    } else {
        ("none", None)
    };
    let final_scope = selection(db)?;
    if final_scope.root_volume != scope.root_volume || final_scope.root_file != scope.root_file {
        return Err("The selected indexed folder changed. Choose the folder again.".into());
    }
    current_time()?;
    check_preview(&cancel, deadline)?;
    reply(state, Some(total), file.map(|pinned| pinned.entry))
}

pub(super) fn run(operation: &str, input: &[u8]) -> Result<()> {
    let path = store::existing_path()?;
    let output = if operation == "agent-scopes" {
        let _: Empty = decode(input)?;
        let mut scopes = Vec::new();
        if let Some(path) = path {
            let (_parent, _pin, db) = store::open_read_only(&path)?;
            let mut query = db.prepare(&format!("{SCOPES} ORDER BY id"))?;
            for scope in query.query_map([], scope_row)? {
                let scope = scope?;
                if scope.root_volume.is_some() && scope.root_file.is_some() {
                    scopes.push(scope);
                }
            }
        }
        json!({"scopes": scopes})
    } else {
        let path = path.ok_or("Choose a folder in File Intelligence and wait for indexing.")?;
        let (_parent, _pin, mut db) = store::open_read_only(&path)?;
        if operation == "agent-largest-log" {
            largest_log(&mut db, decode(input)?)?
        } else {
            find(&mut db, decode(input)?)?
        }
    };
    println!("{output}");
    Ok(())
}
