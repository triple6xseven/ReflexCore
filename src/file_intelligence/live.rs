mod maintenance;
mod reconcile;

use super::*;
use ::windows::core::PCWSTR;
use ::windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
    System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
};
use notifications::{Change, ChangeBatch, Watcher};
pub(super) use reconcile::refresh_snapshot_aliases;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

const MAX_MONITORED_SCOPES: i64 = 4;
const MAX_BATCH_EVENTS: usize = 2048;
const MAX_BATCH_DIRS: usize = 48;
const WAIT_INTERVAL: Duration = Duration::from_millis(400);
const HEALTH_INTERVAL: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Preference {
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
pub(super) struct Settings {
    scope: i64,
    mode: Preference,
}

fn has_preferences(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='monitor_preference')",
        [], |row| row.get(0),
    )?)
}

fn stored_preference(mode: Option<&str>) -> Result<Preference> {
    match mode {
        Some("enabled") => Ok(Preference::Enabled),
        Some("paused") => Ok(Preference::Paused),
        None => Ok(Preference::Disabled),
        _ => Err("Invalid stored monitor preference".into()),
    }
}

pub(super) fn preference(db: &Connection, scope: i64) -> Result<Preference> {
    if !has_preferences(db)? {
        return Ok(Preference::Disabled);
    }
    let mode: Option<String> = db
        .query_row(
            "SELECT mode FROM monitor_preference WHERE scope=?",
            [scope],
            |row| row.get(0),
        )
        .optional()?;
    stored_preference(mode.as_deref())
}

// One schema check and one bounded join under the caller's read transaction;
// neither a missing optional table nor an empty catalogue creates state.
pub(super) fn catalog(db: &Connection) -> Result<Vec<Scope>> {
    let (column, join) = if has_preferences(db)? {
        (
            "CASE WHEN p.scope IS NULL THEN NULL ELSE coalesce(p.mode,'') END",
            "LEFT JOIN monitor_preference p ON p.scope=s.id",
        )
    } else {
        ("NULL", "")
    };
    let mut statement = db.prepare(&format!(
        "SELECT s.*, {column} AS monitor_mode FROM ({SCOPES}) s
        {join} ORDER BY s.id LIMIT ?"
    ))?;
    let mut rows = statement.query([MAX_SCOPES + 1])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        if result.len() >= MAX_SCOPES as usize {
            return Err("File index exceeds the supported scope limit".into());
        }
        let mut scope = scope_row(row)?;
        if result
            .last()
            .is_some_and(|last: &Scope| last.id == scope.id)
        {
            return Err("Duplicate stored monitor preference".into());
        }
        let mode: Option<String> = row.get("monitor_mode")?;
        scope.monitoring = stored_preference(mode.as_deref())?;
        result.push(scope);
    }
    Ok(result)
}

pub(super) fn configure(db: &mut Connection, settings: Settings) -> Result<Json> {
    store::enable_writer(db)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    load_scope(&tx, settings.scope)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS monitor_preference(
            scope INTEGER PRIMARY KEY REFERENCES scope(id) ON DELETE CASCADE,
            mode TEXT NOT NULL CHECK(mode IN ('enabled','paused'))
        )",
    )?;
    if settings.mode == Preference::Enabled
        && preference(&tx, settings.scope)? != Preference::Enabled
    {
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM monitor_preference WHERE mode='enabled'",
            [],
            |row| row.get(0),
        )?;
        if count >= MAX_MONITORED_SCOPES {
            return Err("Stop one of the four enabled scopes before adding another".into());
        }
    }
    if settings.mode == Preference::Disabled {
        tx.execute(
            "DELETE FROM monitor_preference WHERE scope=?",
            [settings.scope],
        )?;
    } else {
        tx.execute(
            "INSERT INTO monitor_preference(scope,mode) VALUES(?,?)
             ON CONFLICT(scope) DO UPDATE SET mode=excluded.mode",
            params![settings.scope, settings.mode.as_str()],
        )?;
    }
    tx.commit()?;
    Ok(json!({"scope":settings.scope,"monitoring":settings.mode}))
}

struct Lease(HANDLE);

impl Lease {
    fn acquire(private_dir: &Path, id: i64) -> Result<Self> {
        let key = format!(
            "{}:{id}",
            windows::fold(private_dir.to_str().ok_or("Invalid index folder")?)
        );
        let name = format!(
            "Local\\ReflexCore.FileMonitor.{:x}",
            Sha256::digest(key.as_bytes())
        );
        let wide: Vec<u16> = OsStr::new(&name).encode_wide().chain(Some(0)).collect();
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }?;
        let wait = unsafe { WaitForSingleObject(handle, 0) };
        if !matches!(wait, WAIT_OBJECT_0 | WAIT_ABANDONED) {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Err("This indexed scope already has a monitoring worker".into());
        }
        Ok(Self(handle))
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Default)]
struct Activity {
    events: u64,
    batches: u64,
    gaps: u64,
    created: u64,
    removed: u64,
    modified: u64,
    rename_pairs: u64,
    last_change_ms: Option<i64>,
    last_reconciled_ms: Option<i64>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

impl Activity {
    fn report(
        &self,
        phase: &str,
        scope: &Scope,
        dirty_dirs: usize,
        elapsed: Duration,
        detail: Option<&str>,
    ) {
        eprintln!(
            "{}",
            json!({
                "phase":phase,"scope":scope.id,"generation":scope.generation,
                "files":scope.files,"dirs":scope.dirs,"skipped":scope.skipped,
                "coverage":scope.coverage,"snapshot":"cached","elapsed_ms":elapsed.as_millis(),
                "scanned_utc_ms":scope.scanned_utc_ms,
                "events":self.events,"batches":self.batches,"gaps":self.gaps,"dirty_dirs":dirty_dirs,
                "created":self.created,"removed":self.removed,"modified":self.modified,
                "rename_pairs":self.rename_pairs,"last_change_ms":self.last_change_ms,
                "last_reconciled_ms":self.last_reconciled_ms,"detail":detail,
            })
        );
    }

    fn observe(&mut self, events: &[Change]) {
        self.events += events.len() as u64;
        for event in events {
            match event.action {
                1 => self.created += 1,
                2 => self.removed += 1,
                3 => self.modified += 1,
                _ => {}
            }
        }
        self.rename_pairs += events
            .windows(2)
            .filter(|pair| pair[0].action == 4 && pair[1].action == 5)
            .count() as u64;
        self.last_change_ms = Some(now_ms());
    }

    fn ready(&mut self, scope: &Scope, dirty_dirs: usize, elapsed: Duration) {
        self.batches += 1;
        self.last_reconciled_ms = Some(now_ms());
        let phase = if scope.coverage == "complete" {
            "monitoring"
        } else {
            "partial"
        };
        self.report(phase, scope, dirty_dirs, elapsed, None);
    }
}

fn running(db: &Connection, id: i64, cancel: &AtomicBool) -> Result<bool> {
    Ok(!cancel.load(Ordering::Acquire) && preference(db, id)? == Preference::Enabled)
}

fn still_present(scope: &Scope) -> bool {
    scope.root_volume.is_some() && scope.root_file.is_some() && live_scope(scope).is_ok()
}

fn visible_hint(root: &Path, private_dir: &Path, event: &Change) -> bool {
    if !event.path.components().all(|part| matches!(
        part, Component::Normal(name) if name.to_str().is_some_and(|name| local_files::index_name(name) && !windows::excluded(name))
    )) {
        return false;
    }
    let target = root.join(&event.path);
    !target.ancestors().any(|parent| {
        parent
            .as_os_str()
            .eq_ignore_ascii_case(private_dir.as_os_str())
    })
}

pub(super) fn watch(
    db: &mut Connection,
    id: i64,
    private_dir: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<Json> {
    let _lease = Lease::acquire(private_dir, id)?;
    let mut scope = load_scope(db, id)?;
    if !running(db, id, cancel)? {
        return Err("Enable monitoring for this indexed scope first".into());
    }
    if scope.root_volume.is_none() || scope.root_file.is_none() {
        return Err("Monitoring requires an identified local root".into());
    }
    // Build the three optional monitor indexes together, with the selected
    // scope still authorized and Stop able to interrupt a long SQLite build.
    store::enable_writer(db)?;
    let stopped = Arc::clone(cancel);
    let prepared = store::interruptible(
        db,
        move || stopped.load(Ordering::Acquire),
        |db| maintenance::prepare(db, &scope, cancel),
    );
    let ready = match prepared {
        Err(err)
            if cancel.load(Ordering::Acquire)
                && db.is_autocommit()
                && matches!(
                    err.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(code, _))
                        if code.code == rusqlite::ErrorCode::OperationInterrupted
                ) =>
        {
            false
        }
        outcome => outcome?,
    };
    if !ready || cancel.load(Ordering::Acquire) {
        return Ok(json!({"scope":id,"stopped":true}));
    }

    let mut activity = Activity::default();
    let mut stream = None;
    let mut catch_up = true;
    let mut retry_at = Instant::now();
    let mut last_health = Instant::now();
    let mut last_tick = now_ms();
    while running(db, id, cancel)? {
        if stream.is_none() {
            if Instant::now() < retry_at {
                std::thread::sleep(WAIT_INTERVAL);
                continue;
            }
            stream = live_scope(&scope)
                .ok()
                .and_then(|root| Watcher::open(root).ok());
            if stream.is_none() {
                activity.report(
                    "unavailable",
                    &scope,
                    0,
                    Duration::ZERO,
                    Some("The original scope is unavailable. The saved snapshot is retained."),
                );
                retry_at = Instant::now() + HEALTH_INTERVAL;
                continue;
            }
            // The watcher is armed before catch-up. Any changes during the
            // scan are drained and witnessed independently on the next pass.
            catch_up = true;
        }

        if catch_up {
            if Instant::now() < retry_at {
                std::thread::sleep(WAIT_INTERVAL);
                continue;
            }
            let started = Instant::now();
            let phase = if activity.last_reconciled_ms.is_none() {
                "indexing"
            } else {
                "reconciling"
            };
            activity.report(
                phase,
                &scope,
                0,
                Duration::ZERO,
                Some("Reconciling the gap in observation history."),
            );
            let request = Scan {
                root: PathBuf::from(&scope.root),
            };
            match request
                .pin()
                .and_then(|pinned| scan(db, pinned, private_dir, cancel, Some(&scope)))
            {
                Ok(updated) => {
                    scope = updated;
                    catch_up = false;
                    last_health = Instant::now();
                    last_tick = now_ms();
                    // Do not publish a live stamp before checking queued
                    // events from the just-completed reconciliation.
                    match stream.as_mut().expect("armed").wait(Duration::ZERO) {
                        Ok(ChangeBatch::Idle) => activity.ready(&scope, 0, started.elapsed()),
                        Ok(batch) => {
                            let before = activity.batches;
                            if handle_batch(
                                db,
                                private_dir,
                                cancel,
                                &mut scope,
                                &mut activity,
                                batch,
                                stream.as_mut().expect("armed"),
                            )? {
                                if activity.batches == before && running(db, id, cancel)? {
                                    activity.ready(&scope, 0, started.elapsed());
                                }
                            } else {
                                catch_up = true;
                                retry_at = Instant::now() + Duration::from_secs(1);
                            }
                        }
                        Err(_) => {
                            activity.gaps += 1;
                            activity.report(
                                "stale",
                                &scope,
                                0,
                                started.elapsed(),
                                Some("The watcher lost continuity during the scan."),
                            );
                            stream = None;
                        }
                    }
                }
                Err(_) if !running(db, id, cancel)? => break,
                Err(_) => {
                    activity.gaps += 1;
                    activity.report(
                        "stale",
                        &scope,
                        0,
                        started.elapsed(),
                        Some("The last snapshot is retained because reconciliation failed."),
                    );
                    stream = None;
                    retry_at = Instant::now() + HEALTH_INTERVAL;
                }
            }
            continue;
        }

        let tick = now_ms();
        if !(0..=4_000).contains(&(tick - last_tick)) {
            activity.gaps += 1;
            activity.report(
                "stale",
                &scope,
                0,
                Duration::ZERO,
                Some("Monitoring paused or the system clock changed."),
            );
            stream = None;
            last_tick = tick;
            continue;
        }
        last_tick = tick;
        if last_health.elapsed() >= HEALTH_INTERVAL {
            last_health = Instant::now();
            let latest = load_scope(db, id)?;
            if latest.root_volume == scope.root_volume
                && latest.root_file == scope.root_file
                && latest.generation != scope.generation
            {
                scope = latest;
                activity.gaps += 1;
                activity.report(
                    "stale",
                    &scope,
                    0,
                    Duration::ZERO,
                    Some("A manual refresh replaced the watched snapshot."),
                );
                stream = None;
                continue;
            }
            if !still_present(&scope) {
                activity.gaps += 1;
                activity.report(
                    "unavailable",
                    &scope,
                    0,
                    Duration::ZERO,
                    Some("The original folder or volume is unavailable."),
                );
                stream = None;
                continue;
            }
        }
        let watcher = stream.as_mut().expect("armed");
        match watcher.wait(WAIT_INTERVAL) {
            Ok(ChangeBatch::Idle) => {}
            Ok(batch) => {
                if !handle_batch(
                    db,
                    private_dir,
                    cancel,
                    &mut scope,
                    &mut activity,
                    batch,
                    watcher,
                )? {
                    catch_up = true;
                    retry_at = Instant::now() + Duration::from_secs(1);
                }
            }
            Err(_) => {
                activity.gaps += 1;
                activity.report(
                    "stale",
                    &scope,
                    0,
                    Duration::ZERO,
                    Some("Windows stopped delivering reliable directory notifications."),
                );
                stream = None;
                retry_at = Instant::now() + Duration::from_secs(1);
            }
        }
    }
    Ok(json!({"scope":id,"stopped":true}))
}

fn handle_batch(
    db: &mut Connection,
    private_dir: &Path,
    cancel: &Arc<AtomicBool>,
    scope: &mut Scope,
    activity: &mut Activity,
    first: ChangeBatch,
    watcher: &mut Watcher,
) -> Result<bool> {
    if !running(db, scope.id, cancel)? {
        return Ok(true);
    }
    let started = Instant::now();
    let mut events = match first {
        ChangeBatch::Events(events) => events,
        ChangeBatch::Idle => return Ok(true),
        ChangeBatch::Lost => return gap(scope, activity, started),
    };
    for _ in 0..4 {
        match watcher.wait(Duration::from_millis(15)) {
            Ok(ChangeBatch::Idle) => break,
            Ok(ChangeBatch::Events(more)) if events.len() + more.len() <= MAX_BATCH_EVENTS => {
                events.extend(more);
            }
            _ => return gap(scope, activity, started),
        }
    }
    if events.len() > MAX_BATCH_EVENTS {
        return gap(scope, activity, started);
    }
    events.retain(|event| visible_hint(Path::new(&scope.root), private_dir, event));
    if events.is_empty() {
        return Ok(true);
    }
    activity.observe(&events);
    let mut parents: BTreeSet<PathBuf> = events
        .iter()
        .filter_map(|event| event.path.parent().map(Path::to_owned))
        .collect();
    if parents.len() > MAX_BATCH_DIRS {
        return gap(scope, activity, started);
    }
    activity.report("reconciling", scope, parents.len(), Duration::ZERO, None);
    let stopped = Arc::clone(cancel);
    let update = store::interruptible(
        db,
        move || stopped.load(Ordering::Acquire),
        |db| reconcile::apply(db, scope, &events, &mut parents, private_dir, cancel),
    );
    match update {
        Ok(updated) => {
            *scope = updated;
            activity.ready(scope, parents.len(), started.elapsed());
            Ok(true)
        }
        Err(_) if !running(db, scope.id, cancel)? => Ok(true),
        Err(_) => gap(scope, activity, started),
    }
}

fn gap(scope: &Scope, activity: &mut Activity, started: Instant) -> Result<bool> {
    activity.gaps += 1;
    activity.report(
        "stale",
        scope,
        0,
        started.elapsed(),
        Some("Notifications were incomplete. The saved snapshot will be reconciled."),
    );
    Ok(false)
}
