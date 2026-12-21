use super::*;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::de::DeserializeOwned;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};

const MAX_LOG: u64 = 16 * 1024 * 1024;
const MAX_DB: u64 = 64 * 1024 * 1024;
const SOURCE: &str = "approaches.tsv";

pub(super) fn root(path: &Path) -> Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let components: Vec<_> = path
        .iter()
        .rev()
        .take(4)
        .map(|p| p.to_string_lossy())
        .collect();
    if components.len() != 4
        || !components
            .iter()
            .zip(["learning", "reflex-lobby", "addons", "cstrike"])
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        return Err("learning directory is outside the configured game layout".into());
    }
    for ancestor in path.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(m) if m.file_attributes() & 0x400 == 0 && m.is_dir() => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && ancestor == path => {}
            _ => return Err("invalid or redirected learning directory".into()),
        }
    }
    Ok(path)
}

pub(super) fn safe_file(path: &Path, max: u64) -> Result<Option<File>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 && m.len() <= max => {
            Ok(Some(File::open(path)?))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err("invalid, redirected or oversized learning data".into()),
    }
}

pub(super) fn read_text(path: &Path, max: u64) -> Result<Option<String>> {
    let Some(file) = safe_file(path, max)? else {
        return Ok(None);
    };
    let mut buf = Vec::new();
    file.take(max + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        return Err("learning data exceeded size bound".into());
    }
    Ok(Some(String::from_utf8(buf)?))
}

pub(super) fn json_file<T: DeserializeOwned>(path: &Path, max: u64) -> Result<T> {
    Ok(serde_json::from_str(
        &read_text(path, max)?.ok_or("missing evidence file")?,
    )?)
}

pub(super) fn scope(path: &Path) -> Result<Option<(String, String)>> {
    let parent = path.parent().ok_or("missing lobby directory")?;
    let read = |file: &str, len: usize| -> Result<Option<String>> {
        let value = read_text(&parent.join(file), 80)?;
        let value = value.map(|s| s.trim_end_matches(['\r', '\n']).to_owned());
        if value.as_deref().is_some_and(|s| !digest(s, len)) {
            return Err("invalid lobby identity".into());
        }
        Ok(value)
    };
    Ok(read("learning-map.txt", 64)?.zip(read("learning-session.txt", 32)?))
}

pub(super) fn baseline(path: &Path) -> Result<Option<String>> {
    let identity = path
        .parent()
        .ok_or("missing lobby directory")?
        .join("learning-behavior.txt");
    let value = read_text(&identity, 80)?.map(|s| s.trim_end_matches(['\r', '\n']).to_owned());
    if value.as_deref().is_some_and(|s| !digest(s, 64)) {
        return Err("invalid baseline behavior identity".into());
    }
    Ok(value)
}

fn mode(path: &Path) -> Result<(Mode, bool)> {
    match read_text(&path.join("mode.txt"), 12)? {
        Some(s) => Ok((Mode::parse(&s)?, true)),
        None => Ok((Mode::Off, false)),
    }
}

pub(super) fn atomic(path: &Path, payload: &[u8]) -> Result<()> {
    // All publications take place in the same ACL-protected directory.
    let tmp = path.with_extension(format!("{}.pending", crate::task_integrity::run_id()));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(payload)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn next<'a>(fields: &mut impl Iterator<Item = &'a str>) -> Result<&'a str> {
    fields.next().ok_or_else(|| "missing approach field".into())
}

fn bit(s: &str) -> Result<bool> {
    match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err("expected approach outcome bit".into()),
    }
}

fn parse(line: &str) -> Result<Episode> {
    let mut fields = line.trim_end_matches(['\r', '\n']).split_ascii_whitespace();
    if fields.next() != Some("rc_approach_v1") {
        return Err("incompatible approach log".into());
    }
    let map_sha = next(&mut fields)?.into();
    let id = Identity {
        session: next(&mut fields)?.into(),
        round: next(&mut fields)?.parse()?,
        life: next(&mut fields)?.parse()?,
        userid: next(&mut fields)?.parse()?,
        sequence: next(&mut fields)?.parse()?,
    };
    let team = next(&mut fields)?.parse()?;
    let goal = next(&mut fields)?.parse()?;
    let selected = next(&mut fields)?.parse()?;
    let first = read_candidate(&mut fields)?;
    let other = read_candidate(&mut fields)?;
    if other.option == 0 && other.features != [0; FEATURES] {
        return Err("ambiguous absent alternate".into());
    }
    let behavior = next(&mut fields)?.into();
    let effect = Effect {
        elapsed_ms: next(&mut fields)?.parse()?,
        progress_bp: next(&mut fields)?.parse()?,
        stall_ms: next(&mut fields)?.parse()?,
        damage: next(&mut fields)?.parse()?,
        reached: bit(next(&mut fields)?)?,
        engaged: bit(next(&mut fields)?)?,
    };
    let row = Episode {
        id,
        map_sha,
        team,
        goal,
        first,
        other: (other.option != 0).then_some(other),
        selected,
        behavior,
        effect,
    };
    if fields.next().is_some() || !row.valid() {
        return Err("untrusted or incomplete approach outcome".into());
    }
    Ok(row)
}

fn read_candidate<'a>(fields: &mut impl Iterator<Item = &'a str>) -> Result<Candidate> {
    let option = next(fields)?.parse()?;
    let mut features = [0; FEATURES];
    for feature in &mut features {
        *feature = next(fields)?.parse()?;
    }
    Ok(Candidate { option, features })
}

fn log(path: &Path, map: &str) -> Result<Vec<Episode>> {
    let Some(file) = safe_file(&path.join(SOURCE), MAX_LOG)? else {
        return Ok(Vec::new());
    };
    let mut source = BufReader::new(file.take(MAX_LOG + 1));
    let mut buf = String::new();
    let mut rows = Vec::new();
    let mut identities = BTreeSet::new();
    let mut count = 0;
    loop {
        buf.clear();
        // Source accepts exactly one bounded line per attempt. A writer may be
        // appending the last line while we read, so wait for its next complete snapshot.
        let len = (&mut source).take(513).read_line(&mut buf)?;
        if len == 0 {
            break;
        }
        if len > 512 || count >= MAX_ROWS {
            return Err("approach replay bound exceeded".into());
        }
        if !buf.ends_with('\n') {
            break;
        }
        count += 1;
        let row = parse(&buf)?;
        if !identities.insert(row.id.key()) {
            return Err("duplicate approach receipt".into());
        }
        if row.map_sha == map {
            rows.push(row);
        }
    }
    Ok(rows)
}

pub(super) fn db(path: &Path, writable: bool) -> Result<Option<Connection>> {
    let file = path.join("approach-v1.sqlite");
    let found = safe_file(&file, MAX_DB)?;
    if found.is_none() && !writable {
        return Ok(None);
    }
    drop(found);
    for extension in [
        "approach-v1.sqlite-wal",
        "approach-v1.sqlite-shm",
        "approach-v1.sqlite-journal",
    ] {
        drop(safe_file(&path.join(extension), MAX_DB)?);
    }
    let connection = Connection::open_with_flags(
        file,
        if writable {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        },
    )?;
    connection.busy_timeout(Duration::from_millis(300))?;
    if writable {
        connection.execute_batch(
            "PRAGMA journal_mode=DELETE;
            PRAGMA synchronous=FULL;
            PRAGMA max_page_count=16384;
            CREATE TABLE IF NOT EXISTS fit (
                id INTEGER PRIMARY KEY,
                map_sha TEXT NOT NULL, data_sha TEXT NOT NULL,
                reserved_updates INTEGER NOT NULL,
                started INTEGER NOT NULL,
                state TEXT NOT NULL,
                candidate_sha TEXT, payload TEXT
            );
            CREATE UNIQUE INDEX IF NOT EXISTS one_cs_fit ON fit((1)) WHERE state='running';",
        )?;
    }
    Ok(Some(connection))
}

pub(super) fn load_artifact(path: &Path, sha: &str) -> Result<Option<Artifact>> {
    let Some(db) = db(path, false)? else {
        return Ok(None);
    };
    let payload: Option<String> = db
        .query_row(
            "SELECT payload FROM fit WHERE state='finished' AND candidate_sha=?1",
            [sha],
            |r| r.get(0),
        )
        .optional()?;
    let Some(payload) = payload else {
        return Ok(None);
    };
    if payload.len() > 32_768 {
        return Err("oversized checkpoint".into());
    }
    let artifact: Artifact = serde_json::from_str(&payload)?;
    if !artifact.valid() || hash(&artifact)? != sha {
        return Err("invalid checkpoint digest".into());
    }
    Ok(Some(artifact))
}

const FIT_WINDOW_S: i64 = 3600 - 120;

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum FitAvailability {
    Available,
    AttemptsExhausted,
    UpdatesExhausted,
    WindowExpired,
    ClockUncertain,
}

fn fit_availability(
    attempts: u32,
    updates: u32,
    earliest: Option<i64>,
    now: i64,
) -> FitAvailability {
    use FitAvailability::*;
    if attempts >= FITS {
        AttemptsExhausted
    } else if updates > MAX_UPDATES - FIT_UPDATES {
        UpdatesExhausted
    } else if earliest.is_some_and(|start| now < start) {
        ClockUncertain
    } else if earliest.is_some_and(|start| now.saturating_sub(start) > FIT_WINDOW_S) {
        WindowExpired
    } else {
        Available
    }
}

fn fit_totals(db: &Connection) -> Result<(u32, u32, Option<i64>, i64)> {
    Ok(db.query_row(
        "SELECT COUNT(*),COALESCE(SUM(reserved_updates),0),MIN(started),unixepoch() FROM fit",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?)
}

pub(super) fn status(path: &Path) -> Result<()> {
    let path = root(path)?;
    let (mode, _) = mode(&path)?;
    let scope = scope(&path)?;
    let source = baseline(&path)?;
    let mut busy = false;
    let mut latest: Option<String> = None;
    let mut v2_status = None;
    let mut experience_entries = 0;
    let mut budget = (0, 0, None, 0);
    if let Some(db) = db(&path, false)? {
        budget = fit_totals(&db)?;
        busy = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM fit WHERE state='running')",
            [],
            |r| r.get(0),
        )?;
        if let Some((map, _)) = &scope {
            latest = db
                .query_row(
                    "SELECT candidate_sha FROM fit
                WHERE state='finished' AND map_sha=?1 AND json_valid(payload)
                AND json_extract(payload,'$.schema')=?2 ORDER BY id DESC LIMIT 1",
                    params![map, STUDY],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(controller) = &source {
                // Inactive v2 evidence must not make legacy Learning unavailable.
                v2_status = super::status_v2::read(&db, &path, map, controller)
                    .ok()
                    .flatten();
            }
        }
    }
    if let Some(candidate) = &latest {
        let selected =
            load_artifact(&path, candidate)?.filter(|a| Some(&a.baseline_sha) == source.as_ref());
        experience_entries = selected.as_ref().map_or(0, |a| a.experience.len());
        if selected.is_none() {
            latest = None;
        }
    }
    let (observed_samples, samples) = if let (Some((map, _)), Some(base)) = (&scope, &source) {
        let rows = log(&path, map)?;
        (
            rows.len(),
            rows.iter().filter(|row| row.behavior == *base).count(),
        )
    } else {
        (0, 0)
    };
    let legacy_marker_present = read_text(&path.join("experience-active.txt"), 80)?.is_some();
    println!(
        "{}",
        serde_json::json!({"schema":"reflexcore.cs16.learning.status.v1",
        "ready":scope.is_some() && source.is_some(),
        "session":scope.as_ref().map(|(_, session)| session),"mode":mode.name(),"samples":samples,"observed_samples":observed_samples,"latest_candidate":latest,
        "experience_entries":experience_entries,"v2_status":v2_status,"active_experience":null,"legacy_marker_present":legacy_marker_present,
        "active_checkpoint":null,"qualification":"NOT_RUN","busy":busy,
        "fit_budget":{"availability":fit_availability(budget.0,budget.1,budget.2,budget.3),
                      "attempts_reserved":budget.0,"updates_reserved":budget.1,
                      "attempts_remaining":FITS.saturating_sub(budget.0),
                      "updates_remaining":MAX_UPDATES.saturating_sub(budget.1)}})
    );
    Ok(())
}

pub(super) fn set_mode(path: &Path, mode: Mode) -> Result<()> {
    set_mode_for_session(path, mode, None)
}

pub(super) fn set_mode_for_session(path: &Path, mode: Mode, expected: Option<&str>) -> Result<()> {
    let path = root(path)?;
    if let Some(expected) = expected {
        if !digest(expected, 32) || !scope(&path)?.is_some_and(|(_, session)| session == expected) {
            return Err("learning command does not match the owned lobby session".into());
        }
    }
    if !path.exists() {
        fs::create_dir(&path)?;
    }
    drop(safe_file(&path.join("mode.txt"), 12)?);
    atomic(
        &path.join("mode.txt"),
        format!("{}\n", mode.name()).as_bytes(),
    )?;
    println!(
        "{}",
        serde_json::json!({"schema":"reflexcore.cs16.learning.mode.v1","mode":mode.name()})
    );
    Ok(())
}

pub(super) fn cancel(path: &Path) -> Result<()> {
    let path = root(path)?;
    let Some(db) = db(&path, false)? else {
        return Err("no retained fit".into());
    };
    let id: i64 = db
        .query_row("SELECT id FROM fit WHERE state='running'", [], |r| r.get(0))
        .optional()?
        .ok_or("no in-progress fit")?;
    atomic(&path.join("fit.stop"), id.to_string().as_bytes())?;
    println!(
        "{}",
        serde_json::json!({"cancellation_requested":true,"attempt":id})
    );
    Ok(())
}

pub(super) fn fit_owner(path: &Path) -> Result<File> {
    // The Windows handle is released on process exit. Only its new exclusive
    // owner can classify a previous unclosed reservation as interrupted.
    let lease = path.join("fit.owner");
    if fs::symlink_metadata(&lease).is_ok_and(|m| !m.is_file() || m.file_attributes() & 0x400 != 0)
    {
        return Err("invalid fit owner file".into());
    }
    Ok(OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .share_mode(0)
        .open(lease)?)
}

pub(super) fn reserve_fit(
    db: &mut Connection,
    map: &str,
    data_sha: &str,
    deadline: Instant,
    v2: bool,
) -> Result<i64> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "UPDATE fit SET state='interrupted' WHERE state='running'",
        [],
    )?;
    let (fits, updates, earliest, now) = fit_totals(&tx)?;
    if fit_availability(fits, updates, earliest, now) != FitAvailability::Available {
        tx.commit()?;
        return Err("approach study fitting allowance exhausted".into());
    }
    let duplicate: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM fit WHERE map_sha=?1 AND data_sha=?2 AND state='finished')",
        params![map, data_sha],
        |r| r.get(0),
    )?;
    if duplicate {
        tx.commit()?;
        return Err("a candidate already exists for the frozen training set".into());
    }
    let headroom = crate::neural_runtime::local_resource_headroom()?;
    if Instant::now() >= deadline
        || headroom.available < (if v2 { 1536 } else { 768 }) * 1024 * 1024
        || headroom.commit < (if v2 { 2 } else { 1 }) * 1024 * 1024 * 1024
    {
        return Err("insufficient Windows resource headroom for a fit".into());
    }
    tx.execute("INSERT INTO fit(map_sha,data_sha,reserved_updates,started,state) VALUES(?1,?2,?3,?4,'running')",
        params![map,data_sha,FIT_UPDATES,now])?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(id)
}

pub(super) fn fit(path: &Path) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(55);
    let path = root(path)?;
    let (map, _) = scope(&path)?.ok_or("no owned lobby identity")?;
    if mode(&path)?.0 != Mode::Learn {
        return Err("choose Learn while playing before fitting".into());
    }
    let base = baseline(&path)?.ok_or("missing baseline behavior identity")?;
    let mut rows = log(&path, &map)?;
    rows.retain(|row| row.behavior == base);
    if rows.len() < TRAIN_EPISODES {
        return Err("24 eligible completed approaches required".into());
    }
    rows.truncate(TRAIN_EPISODES);
    let data_sha = hash(&rows)?;
    let _owner = fit_owner(&path)?;
    let mut db = db(&path, true)?.ok_or("could not open learning ledger")?;
    let id = reserve_fit(&mut db, &map, &data_sha, deadline, false)?;
    let stop = path.join("fit.stop");
    let cancelled = || {
        Instant::now() >= deadline
            || crate::task_integrity::cancelled()
            || mode(&path).map_or(true, |value| value.0 != Mode::Learn)
            || read_text(&stop, 32)
                .map_or(true, |v| v.as_deref().is_some_and(|s| s == id.to_string()))
    };
    let outcome = fit_rows(&rows, cancelled);
    match outcome {
        Ok(artifact) if !cancelled() => {
            if artifact.data_sha != data_sha {
                return Err("frozen training identity changed".into());
            }
            let sha = hash(&artifact)?;
            // An orphaned export has no effect. Publish the completed receipt after writing the immutable export.
            if let Err(error) =
                save_experience_artifact(&path, &map, &sha, &base, &artifact.experience)
            {
                db.execute(
                    "UPDATE fit SET state='refused' WHERE id=?1 AND state='running'",
                    [id],
                )?;
                return Err(error);
            }
            if cancelled() {
                db.execute(
                    "UPDATE fit SET state='cancelled' WHERE id=?1 AND state='running'",
                    [id],
                )?;
                return Err("fit cancelled before publication".into());
            }
            db.execute("UPDATE fit SET state='finished',candidate_sha=?2,payload=?3 WHERE id=?1 AND state='running'",
                params![id,sha,serde_json::to_string(&artifact)?])?;
            // Preview includes the observed available alternatives. They were not given outcome labels.
            let row = &rows[0];
            let candidates: Vec<_> = std::iter::once(row.first).chain(row.other).collect();
            let baseline =
                rank(&candidates, row.team, row.goal, &[], None).map(|(c, cost)| (c.option, cost));
            let adapted = rank(&candidates, row.team, row.goal, &artifact.experience, None)
                .map(|(c, cost)| (c.option, cost));
            let neural = rank(
                &candidates,
                row.team,
                row.goal,
                &artifact.experience,
                Some(&artifact.scorer),
            )
            .map(|(c, cost)| (c.option, cost));
            println!(
                "{}",
                serde_json::json!({"schema":"reflexcore.cs16.learning.fit.v1",
                "state":"candidate_saved","candidate":sha,"samples":rows.len(),"updates":artifact.updates,
                "parameters":PARAMS,"threads":1,"qualification":"NOT_RUN","scorer_active":false,
                "initial_weights":artifact.initial_weights_sha,"experience_staged":false,
                "replay_diagnostic":{"baseline":baseline,"experience":adapted,"scorer":neural}})
            );
            Ok(())
        }
        Err(error) => {
            db.execute(
                "UPDATE fit SET state=?2 WHERE id=?1 AND state='running'",
                params![id, if cancelled() { "cancelled" } else { "refused" }],
            )?;
            Err(error)
        }
        Ok(_) => {
            db.execute(
                "UPDATE fit SET state='cancelled' WHERE id=?1 AND state='running'",
                [id],
            )?;
            Err("fit cancelled before publication".into())
        }
    }
}

fn save_experience_artifact(
    path: &Path,
    map: &str,
    sha: &str,
    base: &str,
    entries: &[Experience],
) -> Result<()> {
    let policy = hash(&(base, entries))?;
    let mut text = format!("rc_approach_cost_v1 {map} {sha} {base} {policy}\n");
    for e in entries {
        use std::fmt::Write as _;
        writeln!(
            &mut text,
            "{} {} {} {} {}",
            e.key.team,
            e.key.goal,
            e.key.option,
            e.penalty(),
            e.count
        )?;
    }
    atomic(&path.join(format!("experience-{sha}.txt")), text.as_bytes())
}

pub(super) fn observed_rows(path: &Path, map: &str) -> Result<Vec<Episode>> {
    log(path, map)
}

#[cfg(test)]
mod tests {
    use super::super::tests::episodes;
    use super::*;

    #[test]
    fn fit_status_reports_expired_time_with_unused_slots() {
        use FitAvailability::*;
        assert!(fit_availability(0, 0, None, 0) == Available);
        assert!(fit_availability(1, 300, Some(10_000), 10_000 + FIT_WINDOW_S) == Available);
        assert!(fit_availability(1, 300, Some(10_000), 10_001 + FIT_WINDOW_S) == WindowExpired);
        assert!(fit_availability(1, 300, Some(10_000), 9_999) == ClockUncertain);
        assert!(fit_availability(FITS, 300, None, 0) == AttemptsExhausted);
        assert!(fit_availability(1, MAX_UPDATES - FIT_UPDATES + 1, None, 0) == UpdatesExhausted);
    }

    fn trace(row: &Episode) -> String {
        let c = row.other.unwrap_or(Candidate {
            option: 0,
            features: [0; FEATURES],
        });
        let mut fields = vec![
            "rc_approach_v1".to_owned(),
            row.map_sha.clone(),
            row.id.session.clone(),
        ];
        fields.extend(
            [
                row.id.round,
                row.id.life,
                row.id.userid,
                row.id.sequence,
                u32::from(row.team),
                u32::from(row.goal),
                u32::from(row.selected),
                u32::from(row.first.option),
            ]
            .into_iter()
            .map(|n| n.to_string()),
        );
        fields.extend(row.first.features.map(|n| n.to_string()));
        fields.push(c.option.to_string());
        fields.extend(c.features.map(|n| n.to_string()));
        fields.push(row.behavior.clone());
        fields.extend(
            [
                row.effect.elapsed_ms,
                u32::from(row.effect.progress_bp),
                row.effect.stall_ms,
                u32::from(row.effect.damage),
                u32::from(row.effect.reached),
                u32::from(row.effect.engaged),
            ]
            .into_iter()
            .map(|n| n.to_string()),
        );
        fields.join(" ") + "\n"
    }

    #[test]
    fn bounded_store_round_trip_and_off_freezes_files() {
        let tmp = std::env::temp_dir().join(crate::task_integrity::run_id());
        let root = tmp.join("cstrike/addons/reflex-lobby/learning");
        fs::create_dir_all(&root).unwrap();
        let base = root.parent().unwrap();
        let stored = episodes();
        let row = &stored[0];
        fs::write(base.join("learning-map.txt"), &row.map_sha).unwrap();
        fs::write(base.join("learning-session.txt"), &row.id.session).unwrap();
        fs::write(base.join("learning-behavior.txt"), &row.behavior).unwrap();
        set_mode(&root, Mode::Learn).unwrap();
        assert!(set_mode_for_session(&root, Mode::Off, Some(&"f".repeat(32))).is_err());
        assert_eq!(mode(&root).unwrap().0.name(), "learn");
        set_mode_for_session(&root, Mode::Learn, Some(&row.id.session)).unwrap();
        let mut replay: String = stored.iter().map(trace).collect();
        replay.push_str("incomplete tail");
        fs::write(root.join(SOURCE), replay).unwrap();
        assert_eq!(log(&root, &row.map_sha).unwrap().len(), TRAIN_EPISODES);
        fit(&root).unwrap();
        assert!(!root.join("experience-next.txt").exists());
        assert!(!root.join("experience-active.txt").exists());
        let ledger = db(&root, false).unwrap().unwrap();
        let sha: String = ledger
            .query_row(
                "SELECT candidate_sha FROM fit WHERE state='finished'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let policy = load_artifact(&root, &sha).unwrap().unwrap();
        assert_eq!(policy.data_sha, hash(&stored).unwrap());
        assert_eq!(policy.experience.len(), 2);
        let receipt = format!("experience-{sha}.txt");
        let text = read_text(&root.join(&receipt), 4096).unwrap().unwrap();
        assert!(text.starts_with(&format!(
            "rc_approach_cost_v1 {} {sha} {} ",
            row.map_sha, row.behavior
        )));
        assert_eq!(text.lines().count(), 3);
        assert!(fit(&root)
            .unwrap_err()
            .to_string()
            .contains("already exists"));
        let attempts: u32 = ledger
            .query_row("SELECT COUNT(*) FROM fit", [], |r| r.get(0))
            .unwrap();
        assert_eq!(attempts, 1);
        drop(ledger);
        set_mode(&root, Mode::Off).unwrap();
        assert!(fit(&root).is_err());
        assert_eq!(read_text(&root.join(receipt), 4096).unwrap().unwrap(), text);
        fs::remove_dir_all(tmp).unwrap();
    }
}
