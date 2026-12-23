use crate::{
    changes, freshness, incremental,
    monitor::{self, Control, Mode, Owner, Reason},
    notifications::{Change, ChangeBatch, Watcher},
};
use crate::{
    local_files, pair, publication::Destination, scan, store::Snapshot, windows_scan as windows,
    Result,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

const MARKER: &str = ".fidx-scope.json";
const MANIFEST_LIMIT: u64 = 128 * 1024;
const MAX_ENTRIES: usize = 64;
const MAX_GENERATIONS: usize = 8;
const KEEP_GENERATIONS: usize = 3;
const WATCH_WINDOW: Duration = Duration::from_secs(30);
const WATCH_TICK: Duration = Duration::from_millis(150);
const EVENT_QUIET: Duration = Duration::from_millis(24);
const MAX_WATCH_BATCHES: usize = 8;

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Binding {
    version: u8,
    scope: i64,
    root: String,
    root_volume: String,
    root_file: [u8; 16],
    storage_id: (u64, [u8; 16]),
    token: [u8; 16],
}

struct Scope {
    path: PathBuf,
    storage_id: (u64, [u8; 16]),
    _directory: local_files::Directory,
}

#[derive(Serialize)]
pub(crate) struct Retention {
    scope: i64,
    generation: i64,
    removed: Vec<i64>,
    deferred: Vec<i64>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn busy(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(32 | 33))
}

pub(crate) fn init(root: &Path, path: &Path, scope: i64) -> Result<serde_json::Value> {
    let source = windows::scope(root)?;
    let root = windows::canonical_scope(&source)?;
    let (root_volume, root_file) =
        windows::physical_file_id(local_files::object_identity(source.index_handle()?)?);
    let parent = windows::scope(
        path.parent()
            .ok_or("Expected a new absolute scope directory")?,
    )?;
    parent.require_ntfs()?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid scope directory name")?;
    let destination = windows::canonical_scope(&parent)?.join(name);
    scan::disjoint(&root, &destination)?;
    let root = root.to_str().ok_or("Unsupported source path")?.to_owned();
    let root_file = crate::store::parse_file_id(&root_file)?;
    let token = scan::fresh_token()?;
    let mut created = parent.create_child(name)?;
    let initialized = (|| -> Result<()> {
        let binding = Binding {
            version: 1,
            scope,
            root: root.clone(),
            root_volume,
            root_file,
            storage_id: local_files::object_identity(created.index_handle()?)?.parts(),
            token,
        };
        created.finish_child_setup()?;
        let destination = Destination::open(&destination.join(MARKER))?;
        let mut stage = destination.stage()?;
        serde_json::to_writer(&mut stage.file, &binding)?;
        stage.file.flush()?;
        stage.file.sync_all()?;
        destination.publish(stage)?;
        Ok(())
    })();
    if let Err(error) = initialized {
        // This only marks the exact created directory and fails on a nonempty one.
        let _ = created.remove_created_child();
        return Err(error);
    }
    Ok(json!({"scope":scope, "root":root}))
}

impl Scope {
    fn open(path: &Path) -> Result<Self> {
        let directory = windows::scope(path)?;
        directory.require_ntfs()?;
        let storage_id = local_files::object_identity(directory.index_handle()?)?.parts();
        Ok(Self {
            path: windows::canonical_scope(&directory)?,
            storage_id,
            _directory: directory,
        })
    }

    fn lease(&self, scope: i64) -> Result<(File, Binding)> {
        let path = self.path.join(MARKER);
        let deadline = Instant::now() + Duration::from_secs(2);
        // The small binding file is also the exclusive commit/selection lease.
        // Timeout leaves the holder alone; process exit releases the OS handle.
        let file = loop {
            match OpenOptions::new()
                .read(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&path)
            {
                Ok(file) => break file,
                Err(error) if busy(&error) && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error.into()),
            }
        };
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.file_attributes() & windows::UNSAFE_ATTRIBUTES != 0
            || metadata.len() > MANIFEST_LIMIT
        {
            return Err(invalid("Expected an ordinary bounded scope binding").into());
        }
        let mut bytes = Vec::new();
        (&file).take(MANIFEST_LIMIT + 1).read_to_end(&mut bytes)?;
        let binding: Binding = serde_json::from_slice(&bytes)?;
        if binding.version != 1
            || binding.scope != scope
            || binding.storage_id != self.storage_id
            || binding.token == [0; 16]
        {
            return Err(invalid("The FIDX scope binding does not match this directory").into());
        }
        Ok((file, binding))
    }

    fn path_for(&self, generation: i64) -> PathBuf {
        self.path.join(format!("g-{generation:020}.fidx"))
    }

    fn generations(&self) -> Result<Vec<i64>> {
        let mut generations = Vec::new();
        for (index, entry) in fs::read_dir(&self.path)?.enumerate() {
            if index >= MAX_ENTRIES {
                return Err("FIDX scope directory exceeds the inspection budget".into());
            }
            let name = entry?.file_name();
            let Some(name) = name.to_str() else { continue };
            let lower = name.to_ascii_lowercase();
            let Some(digits) = lower
                .strip_prefix("g-")
                .and_then(|s| s.strip_suffix(".fidx"))
            else {
                continue;
            };
            if digits.len() != 20 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                continue;
            }
            let generation = digits.parse::<i64>()?;
            if lower != name || generation == 0 || generations.len() >= MAX_GENERATIONS {
                return Err("Invalid or excessive managed FIDX generation names".into());
            }
            generations.push(generation);
        }
        generations.sort_unstable();
        if generations
            .windows(2)
            .any(|pair| pair[0].checked_add(1) != Some(pair[1]))
        {
            return Err("Managed FIDX generations are not consecutive".into());
        }
        Ok(generations)
    }

    fn open_generation(&self, binding: &Binding, generation: i64) -> Result<Snapshot> {
        let snapshot = Snapshot::open(&self.path_for(generation), true)?;
        validate(binding, generation, &snapshot)?;
        Ok(snapshot)
    }

    fn open_pair(
        &self,
        binding: &Binding,
        generations: &[i64],
    ) -> Result<(Option<Snapshot>, Option<Snapshot>)> {
        let current = generations
            .last()
            .map(|&generation| self.open_generation(binding, generation))
            .transpose()?;
        let previous = generations
            .iter()
            .rev()
            .nth(1)
            .map(|&generation| self.open_generation(binding, generation))
            .transpose()?;
        if previous.is_none()
            && current
                .as_ref()
                .is_some_and(|snapshot| snapshot.generation() != 1)
        {
            return Err("Managed FIDX predecessor is missing".into());
        }
        Ok((current, previous))
    }
}

fn validate(binding: &Binding, generation: i64, snapshot: &Snapshot) -> io::Result<()> {
    if snapshot.scope() != binding.scope
        || snapshot.generation() != generation
        || snapshot.root() != binding.root
        || snapshot.volume() != Some(binding.root_volume.as_str())
        || snapshot.root_file_id() != Some(binding.root_file)
        || snapshot.managed_token() != Some(binding.token)
        || snapshot.observed_utc_ms().is_none()
    {
        return Err(invalid(
            "FIDX snapshot does not match its managed generation",
        ));
    }
    Ok(())
}

/// Open a *named retained generation*, not the latest. The directory lease
/// serializes opening with managed retention. Once the mapping is open the OS
/// handle pins the same validated file without holding the lease while serving.
pub(crate) fn pinned(path: &Path, scope: i64, generation: i64) -> Result<Snapshot> {
    let dir = Scope::open(path)?;
    let (_lease, binding) = dir.lease(scope)?;
    dir.open_generation(&binding, generation)
}

pub(crate) fn active(path: &Path, scope: i64) -> Result<serde_json::Value> {
    let dir = Scope::open(path)?;
    let (_lease, binding) = dir.lease(scope)?;
    let (current, previous) = dir.open_pair(&binding, &dir.generations()?)?;
    match current {
        Some(current) => Ok(serde_json::to_value(pair::describe(
            &current,
            previous.as_ref(),
        ))?),
        None => Ok(
            json!({"scope":scope,"root":binding.root,"current":null,"previous":null,
                          "comparison":"no_baseline","reason":"empty_scope"}),
        ),
    }
}

pub(crate) fn changes(
    path: &Path,
    scope: i64,
    expected: i64,
    offset: usize,
    limit: usize,
    cancelled: &std::sync::atomic::AtomicBool,
) -> Result<()> {
    let dir = Scope::open(path)?;
    let (lease, binding) = dir.lease(scope)?;
    let generations = dir.generations()?;
    if generations.last().copied() != Some(expected) {
        return Err("The active FIDX generation changed".into());
    }
    let (current, previous) = dir.open_pair(&binding, &generations)?;
    let current = current.ok_or("No committed FIDX generation")?;
    drop(lease);
    let page = changes::compare(&current, previous.as_ref(), offset, limit, cancelled)?;
    if cancelled.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Snapshot comparison cancelled".into());
    }
    crate::reply(page)
}

fn bound_source(root: &Path, storage: &Path, binding: &Binding) -> Result<local_files::Directory> {
    let source = windows::scope(root)?;
    let canonical = windows::canonical_scope(&source)?;
    scan::disjoint(&canonical, storage)?;
    let (volume, file_id) =
        windows::physical_file_id(local_files::object_identity(source.index_handle()?)?);
    if volume != binding.root_volume
        || crate::store::parse_file_id(&file_id)? != binding.root_file
        || canonical.to_str() != Some(binding.root.as_str())
    {
        return Err("The bound FIDX source directory changed".into());
    }
    Ok(source)
}

pub(crate) fn watch_check(
    root: &Path,
    path: &Path,
    scope: i64,
    expected: i64,
) -> Result<freshness::Receipt> {
    let dir = Scope::open(path)?;
    let (lease, binding) = dir.lease(scope)?;
    let generations = dir.generations()?;
    if generations.last().copied() != Some(expected) {
        return Err("The active FIDX generation changed".into());
    }
    let (_current, previous) = dir.open_pair(&binding, &generations)?;
    drop(previous);
    drop(lease);

    let observed = match bound_source(root, &dir.path, &binding) {
        Ok(source) => match Watcher::open(source) {
            Ok(mut watcher) => {
                watch_ready(expected);
                freshness::classify(watcher.wait(Duration::from_secs(2)))
            }
            Err(_) => freshness::Hint::Gap,
        },
        Err(_) => freshness::Hint::SourceChanged,
    };
    let (_lease, current_binding) = dir.lease(scope)?;
    if current_binding != binding || dir.generations()?.last().copied() != Some(expected) {
        return Err("The active FIDX generation changed while observing".into());
    }
    let hint = if bound_source(root, &dir.path, &binding).is_ok() {
        observed
    } else {
        freshness::Hint::SourceChanged
    };
    Ok(freshness::report(expected, hint))
}

fn watch_ready(generation: i64) {
    eprintln!(
        "{}",
        json!({"phase": "watch_ready", "generation":generation})
    );
}

pub(crate) fn advance(
    root: &Path,
    path: &Path,
    scope: i64,
    expected: i64,
) -> Result<scan::Receipt> {
    advance_snapshot(root, path, scope, expected, None, Observation::Direct)
        .map(|(receipt, _)| receipt)
}

pub(crate) fn resume(root: &Path, path: &Path, scope: i64, expected: i64) -> Result<scan::Receipt> {
    if expected <= 0 {
        return Err("Resume requires an existing FIDX generation".into());
    }
    advance_snapshot(
        root,
        path,
        scope,
        expected,
        None,
        Observation::Watch { links: false },
    )
    .map(|(receipt, _)| receipt)
}

pub(crate) fn advance_changes(
    root: &Path,
    path: &Path,
    scope: i64,
    expected: i64,
) -> Result<scan::Receipt> {
    advance_snapshot(
        root,
        path,
        scope,
        expected,
        None,
        Observation::Watch { links: true },
    )
    .map(|(receipt, _)| receipt)
}

enum Observation {
    Direct,
    Watch {
        links: bool,
    },
    Automatic {
        watcher: Option<Watcher>,
        changes: Option<Vec<Change>>,
        late_retry: bool,
    },
}

fn advance_snapshot(
    root: &Path,
    path: &Path,
    scope: i64,
    expected: i64,
    monitored_revision: Option<u64>,
    mut observation: Observation,
) -> Result<(scan::Receipt, Option<Watcher>)> {
    let dir = Scope::open(path)?;
    let (lease, binding) = dir.lease(scope)?;
    let generations = dir.generations()?;
    if generations.last().copied().unwrap_or_default() != expected {
        return Err("The active FIDX generation changed".into());
    }
    if generations.len() == MAX_GENERATIONS {
        return Err("FIDX retention required before another publication".into());
    }
    if let Some(revision) = monitored_revision {
        require_monitor_request(&dir, &binding, revision)?;
    }
    let (current, previous) = dir.open_pair(&binding, &generations)?;
    let source = bound_source(root, &dir.path, &binding)?;
    drop(previous);
    drop(lease);
    let may_retry = matches!(
        observation,
        Observation::Automatic {
            late_retry: false,
            ..
        }
    );
    let (mut watcher, refresh) = match &mut observation {
        Observation::Direct => (None, scan::Refresh::Full { links: false }),
        Observation::Watch { links } => {
            // A restart never assumes continuity. Queue the watch before the full scan.
            let watcher = Watcher::open(bound_source(root, &dir.path, &binding)?)?;
            watch_ready(expected);
            (Some(watcher), scan::Refresh::Full { links: *links })
        }
        Observation::Automatic {
            watcher,
            changes,
            late_retry,
        } => {
            let watcher = match watcher.take() {
                Some(watcher) => watcher,
                None => {
                    let watcher = Watcher::open(bound_source(root, &dir.path, &binding)?)?;
                    watch_ready(expected);
                    watcher
                }
            };
            (
                Some(watcher),
                scan::Refresh::Automatic {
                    changes: changes.as_deref(),
                    fallback: if *late_retry {
                        "late_notification"
                    } else {
                        "notification_gap"
                    },
                },
            )
        }
    };
    let generation = expected.checked_add(1).ok_or("FIDX generation overflow")?;
    let mut commit = None;
    let mut invalidated_before_commit = false;
    let result = scan::collect(
        source,
        current,
        &dir.path_for(generation),
        scope,
        generation,
        Some(binding.token),
        refresh,
        || {
            let (lease, current_binding) = dir.lease(scope)?;
            if current_binding != binding
                || dir.generations()?.last().copied().unwrap_or_default() != expected
            {
                return Err("The active FIDX generation changed before publication".into());
            }
            if let Some(revision) = monitored_revision {
                require_monitor_request(&dir, &binding, revision)?;
            }
            if let Some(watcher) = watcher.as_mut() {
                let hint = freshness::classify(watcher.wait(Duration::ZERO));
                invalidated_before_commit =
                    matches!(hint, freshness::Hint::Events | freshness::Hint::Gap);
                freshness::require_quiet(hint)?;
            }
            commit = Some(lease);
            Ok(())
        },
    );
    drop(commit);
    if may_retry && invalidated_before_commit && result.is_err() {
        // The publish callback refused this exact stage before rename.
        // Reopen the current pair and require a fresh authorized publication
        // after a full scan on a newly armed watcher. Never retry Stop.
        drop(watcher);
        eprintln!(
            "{}",
            json!({"phase":"refresh_invalidated","generation":expected})
        );
        return advance_snapshot(
            root,
            path,
            scope,
            expected,
            monitored_revision,
            Observation::Automatic {
                watcher: None,
                changes: None,
                late_retry: true,
            },
        );
    }
    Ok((result?, watcher))
}

fn require_monitor_request(dir: &Scope, binding: &Binding, revision: u64) -> Result<Control> {
    let control = monitor::load(&dir.path, binding.token)?;
    if control.mode != Mode::Enabled || control.revision != revision {
        return Err("The FIDX monitoring request changed before publication".into());
    }
    Ok(control)
}

fn monitor_receipt(
    root: &Path,
    dir: &Scope,
    binding: &Binding,
    generation: Option<i64>,
    control: Control,
    owned: bool,
) -> Result<serde_json::Value> {
    let (status, reason) = if bound_source(root, &dir.path, binding).is_err() {
        ("unavailable", json!("source_changed"))
    } else {
        match (control.mode, control.reason) {
            (Mode::Stopped, _) => ("stopped", json!("operator")),
            (Mode::Paused, _) => ("paused", json!("operator")),
            (Mode::Enabled, Reason::Watching | Reason::Reconciling)
                if !owned && Owner::try_acquire(binding.token)?.is_some() =>
            {
                ("stale", json!("owner_lost"))
            }
            (Mode::Enabled, Reason::Watching) if control.observed == generation => {
                ("monitoring", json!("watching"))
            }
            (Mode::Enabled, Reason::Watching) => ("stale", json!("generation_changed")),
            (Mode::Enabled, Reason::Reconciling) => ("stale", json!("reconcile_required")),
            (Mode::Enabled, reason) => ("stale", json!(reason)),
        }
    };
    Ok(json!({
        "scope": binding.scope,
        "generation": generation,
        "revision": control.revision,
        "mode": control.mode,
        "status": status,
        "reason": reason
    }))
}

pub(crate) fn monitor_status(root: &Path, path: &Path, scope: i64) -> Result<serde_json::Value> {
    let dir = Scope::open(path)?;
    let (_lease, binding) = dir.lease(scope)?;
    let generations = dir.generations()?;
    dir.open_pair(&binding, &generations)?;
    let control = monitor::load(&dir.path, binding.token)?;
    monitor_receipt(
        root,
        &dir,
        &binding,
        generations.last().copied(),
        control,
        false,
    )
}

pub(crate) fn monitor_control(
    root: &Path,
    path: &Path,
    scope: i64,
    revision: u64,
    mode: Mode,
) -> Result<serde_json::Value> {
    let dir = Scope::open(path)?;
    let (_lease, binding) = dir.lease(scope)?;
    let before = monitor::load(&dir.path, binding.token)?;
    if before.revision != revision {
        return Err("The FIDX monitor control revision changed".into());
    }
    if before.mode == Mode::Stopped && mode == Mode::Paused {
        return Err("Stopped monitoring requires an explicit Start".into());
    }
    let after = if before.mode == mode {
        before
    } else {
        let after = before.request(mode, Reason::Operator)?;
        monitor::save(&dir.path, before, after)?;
        after
    };
    // Persist revocation before inspecting cached observations. A failed
    // readback must never restore the previously authorized worker.
    let generations = dir.generations()?;
    dir.open_pair(&binding, &generations)?;
    monitor_receipt(
        root,
        &dir,
        &binding,
        generations.last().copied(),
        after,
        false,
    )
}

// The same rearmed OS handle supplies every batch. Never plan from a
// prefix of an interval that overflowed or exceeded the bounded drain.
fn pending_changes(
    mut batch: io::Result<ChangeBatch>,
    mut next: impl FnMut() -> io::Result<ChangeBatch>,
) -> io::Result<Option<Vec<Change>>> {
    let mut pending = Vec::new();
    for _ in 0..MAX_WATCH_BATCHES {
        match batch? {
            ChangeBatch::Idle if !pending.is_empty() => return Ok(Some(pending)),
            ChangeBatch::Events(events)
                if !events.is_empty()
                    && events.len() <= incremental::MAX_EVENTS - pending.len() =>
            {
                pending.extend(events);
            }
            _ => return Ok(None),
        }
        batch = next();
    }
    // Preserve a watcher error even if the bounded drain has ended.
    batch?;
    Ok(None)
}

pub(crate) fn monitor_run(
    root: &Path,
    path: &Path,
    scope: i64,
    generation: i64,
    revision: u64,
    start: bool,
    incremental: bool,
) -> Result<()> {
    let dir = Scope::open(path)?;
    let (lease, binding) = dir.lease(scope)?;
    let generations = dir.generations()?;
    if generations.last().copied() != Some(generation) {
        return Err("The active FIDX generation changed".into());
    }
    dir.open_pair(&binding, &generations)?;
    bound_source(root, &dir.path, &binding)?;
    let before = monitor::load(&dir.path, binding.token)?;
    if before.revision != revision {
        return Err("The FIDX monitor control revision changed".into());
    }
    if (before.mode == Mode::Stopped) != start {
        return Err("Use Start for stopped monitoring and Resume otherwise".into());
    }
    let _owner = Owner::try_acquire(binding.token)?
        .ok_or("This FIDX scope already has a monitoring worker")?;
    monitor::admit(&dir.path, before)?;
    let request = before.request(Mode::Enabled, Reason::Reconciling)?;
    monitor::save(&dir.path, before, request)?;
    drop(lease);

    let (_, watcher) = advance_snapshot(
        root,
        path,
        scope,
        generation,
        Some(request.revision),
        Observation::Watch { links: incremental },
    )?;
    let mut watcher = watcher.ok_or("FIDX watcher missing after reconciliation")?;
    let published = generation
        .checked_add(1)
        .ok_or("FIDX generation overflow")?;
    let (lease, current_binding) = dir.lease(scope)?;
    if binding != current_binding || dir.generations()?.last().copied() != Some(published) {
        return Err("The active FIDX generation changed after reconciliation".into());
    }
    let ready = require_monitor_request(&dir, &binding, request.revision)?;
    let initial_hint = watcher.wait(Duration::ZERO);
    let after = match &initial_hint {
        Ok(ChangeBatch::Idle) => ready.observation(Some(published), Reason::Watching),
        Ok(ChangeBatch::Events(events)) if !events.is_empty() => {
            ready.observation(None, Reason::Events)
        }
        _ => ready.observation(None, Reason::NotificationGap),
    };
    monitor::save(&dir.path, ready, after)?;
    let receipt = monitor_receipt(root, &dir, &binding, Some(published), after, true)?;
    drop(lease);
    crate::reply(receipt)?;
    if !incremental && after.reason != Reason::Watching {
        return Ok(());
    }

    let deadline = Instant::now() + WATCH_WINDOW;
    let mut initial_hint = (after.reason != Reason::Watching).then_some(initial_hint);
    loop {
        let timeout = WATCH_TICK.min(deadline.saturating_duration_since(Instant::now()));
        let hint = initial_hint.take().unwrap_or_else(|| watcher.wait(timeout));
        let (lease, current_binding) = dir.lease(scope)?;
        if binding != current_binding {
            return Err("FIDX binding changed while monitoring".into());
        }
        let current = monitor::load(&dir.path, binding.token)?;
        if current.revision != request.revision || current.mode != Mode::Enabled {
            return Ok(());
        }
        let reason = if dir.generations()?.last().copied() != Some(published) {
            Reason::GenerationChanged
        } else {
            match &hint {
                Ok(ChangeBatch::Idle) if Instant::now() < deadline => continue,
                Ok(ChangeBatch::Idle) => Reason::WatchExpired,
                Ok(ChangeBatch::Events(events)) if !events.is_empty() => Reason::Events,
                _ => Reason::NotificationGap,
            }
        };
        let reason = if bound_source(root, &dir.path, &binding).is_ok() {
            reason
        } else {
            Reason::SourceChanged
        };
        if !incremental || !matches!(reason, Reason::Events | Reason::NotificationGap) {
            monitor::save(&dir.path, current, current.observation(None, reason))?;
            return Ok(());
        }
        // Keep enough capacity for both terminal observations and revocation.
        monitor::admit(&dir.path, current)?;
        monitor::save(
            &dir.path,
            current,
            current.observation(None, Reason::Reconciling),
        )?;
        drop(lease);
        let observation = match pending_changes(hint, || watcher.wait(EVENT_QUIET)) {
            Ok(changes) => Observation::Automatic {
                watcher: Some(watcher),
                changes,
                late_retry: false,
            },
            Err(_) => {
                drop(watcher);
                Observation::Automatic {
                    watcher: None,
                    changes: None,
                    late_retry: false,
                }
            }
        };
        let (updated, next_watcher) = advance_snapshot(
            root,
            path,
            scope,
            published,
            Some(request.revision),
            observation,
        )?;
        let (lease, verified_binding) = dir.lease(scope)?;
        if verified_binding != binding
            || dir.generations()?.last().copied() != Some(updated.generation)
        {
            return Err("The active FIDX generation changed after reconciliation".into());
        }
        let current = require_monitor_request(&dir, &binding, request.revision)?;
        // This experimental run owns one follow-up. Its committed result remains
        // readable, but continuity ends when the worker retires.
        let reason = match next_watcher
            .ok_or("FIDX watcher missing after reconciliation")?
            .wait(Duration::ZERO)
        {
            Ok(ChangeBatch::Idle) => Reason::WatchExpired,
            Ok(ChangeBatch::Events(events)) if !events.is_empty() => Reason::Events,
            _ => Reason::NotificationGap,
        };
        let after = current.observation(None, reason);
        monitor::save(&dir.path, current, after)?;
        let receipt = monitor_receipt(root, &dir, &binding, Some(updated.generation), after, true)?;
        drop(lease);
        return crate::reply(receipt);
    }
}

pub(crate) fn retain(path: &Path, scope: i64, expected: i64) -> Result<Retention> {
    let dir = Scope::open(path)?;
    let (_lease, binding) = dir.lease(scope)?;
    let generations = dir.generations()?;
    if generations.last().copied().unwrap_or_default() != expected {
        return Err("The active FIDX generation changed".into());
    }
    let keep_from = generations.len().saturating_sub(KEEP_GENERATIONS);
    // Verify all retained generations and every deletion candidate before
    // changing the directory. A corrupt or unmanaged entry blocks retirement.
    for &generation in &generations {
        dir.open_generation(&binding, generation)?;
    }
    let mut result = Retention {
        scope,
        generation: expected,
        removed: Vec::new(),
        deferred: Vec::new(),
    };
    for (index, &generation) in generations[..keep_from].iter().enumerate() {
        match Snapshot::retire(&dir.path_for(generation), |snapshot| {
            validate(&binding, generation, snapshot)
        }) {
            Ok(()) => result.removed.push(generation),
            Err(error) if busy(&error) => {
                result
                    .deferred
                    .extend_from_slice(&generations[index..keep_from]);
                break;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modification(path: &str) -> ChangeBatch {
        ChangeBatch::Events(vec![Change {
            action: 3,
            path: PathBuf::from(path),
        }])
    }

    #[test]
    fn discarded_notification_batch_forces_full_reconciliation() {
        let first = || Ok(modification("left.txt"));
        let mut batches = [modification("right.txt"), ChangeBatch::Idle].into_iter();
        let events = pending_changes(first(), || Ok(batches.next().unwrap()))
            .unwrap()
            .unwrap();
        assert_eq!(events.len(), 2);
        assert!(pending_changes(first(), || Ok(ChangeBatch::Lost))
            .unwrap()
            .is_none());
        assert!(pending_changes(first(), || Ok(modification("again.txt")))
            .unwrap()
            .is_none());
        assert!(pending_changes(first(), || Err(io::Error::other("watch failed"))).is_err());
    }
}
