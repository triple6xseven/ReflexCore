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

fn selected_scope(db: &Connection, request: &AgentSearch) -> Result<Scope> {
    let scope = load_scope(db, request.scope)?;
    if scope.generation != request.generation
        || scope.root != request.root
        || scope.scanned_utc_ms != request.scanned_utc_ms
    {
        return Err("The selected index snapshot changed. Choose the folder again.".into());
    }
    if scope.root_volume.is_none() || scope.root_file.is_none() {
        return Err("Refresh the indexed folder before using verified Agent search.".into());
    }
    Ok(scope)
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
    let scope = selected_scope(db, &request)?;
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
    let stopped = Arc::clone(&cancel);
    let found = search_with_cancellation(
        db,
        query,
        move || stopped.load(Ordering::Acquire) || Instant::now() >= deadline,
        &mut |_| Ok(()),
    );
    check_preview(&cancel, deadline)?;
    let found = found?;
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
    let final_scope = selected_scope(db, &request)?;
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
        find(&mut db, decode(input)?)?
    };
    println!("{output}");
    Ok(())
}
