//! Opt-in Windows qualification only. The package is pinned by the build,
//! never supplied as a command to execute or as an evidence import.
use super::{
    decision::*,
    ledger::{Ledger, Task},
    registry::{next_path, Registry},
};
use crate::{
    local_files::{self, Directory},
    skill_transfer::{canonical_digest, sha256},
    task_integrity, uia_actions, Result,
};
use rusqlite::{Connection, OpenFlags};
use serde::de::DeserializeOwned;
use serde_json::json;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read as _, Write},
    os::windows::io::OwnedHandle,
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

const FILES: [&str; 5] = [
    "AppChecks.exe",
    "FindForms.exe",
    "FindWpf.exe",
    "ReflexCore.Studio.dll",
    "Fonts/catalog.json",
];
const USAGE: &str = concat!(
    "learning registry replay <library> | learning replay ",
    "teach <library> --allow-owned-input [--learn] | ",
    "apply <library> <new directory> <match-case|whole-word> --allow-owned-input [--windows-find] [--expect-capsule <id>] | ",
    "inspect <study> | choices <kit> <study>... | ",
    "recall <kit> <new directory> <original study> --allow-owned-input [--windows-find] [--expect-capsule <id>] | ",
    "qualify <kit> <new directory> <demonstrate|match-case|whole-word> --allow-owned-input [--learn] [--controls] [--admit-preview]"
);
const PROFILE: &str = "replay-apps-v1.bin";

pub(super) const KIT_TABLE: &str =
    "CREATE TABLE compatibility(digest TEXT PRIMARY KEY,record TEXT NOT NULL)";

struct Kit {
    root: Directory,
    _files: Vec<File>,
    compatibility: serde_json::Value,
}
impl Kit {
    fn id(&self) -> Result<String> {
        Ok(canonical_digest(
            "reflexcore.replay.compatibility.v1",
            &self.compatibility,
        )?)
    }

    fn open(path: &Path) -> Result<Self> {
        let pins = option_env!("REFLEX_REPLAY_KIT_SHA256")
            .ok_or("no owned qualification kit in this build")?;
        let root = Directory::owned_parent(path)?;
        let fonts = Directory::owned_parent(&root.path.join("Fonts"))?;
        if pins.split(',').count() != FILES.len()
            || fs::read_dir(&root.path)?.count() != FILES.len()
            || fs::read_dir(&fonts.path)?.count() != 1
        {
            return Err("wrong qualification package".into());
        }
        let mut files = Vec::new();
        for (name, pin) in FILES.iter().zip(pins.split(',')) {
            let mut file = local_files::open_for_readback(&root.path.join(name))?;
            let bytes = file.metadata()?.len();
            if !local_files::ordinary_single_link(&file)? || bytes > 32 * 1024 * 1024 {
                return Err("invalid Replay package file".into());
            }
            local_files::verify_sha256(&mut file, bytes, pin, "Replay kit changed", || Ok(()))?;
            files.push(file);
        }
        let mut executable = local_files::open_for_readback(&std::env::current_exe()?)?;
        let mut hash = sha2::Sha256::default();
        std::io::copy(&mut executable, &mut hash)?;
        use sha2::Digest;
        let compatibility = json!({
            "profile":"owned_windows_search_v1","action":"set_one_filter_on_v1",
            "evidence":"scoped_candidates_v1",
            "verifier":"fixture_search_counts_v1", "features":"one_pending_filter_v1",
            "owner":format!("{:x}",hash.finalize()), "adapter":"replay_uia_v1",
            "artifacts": FILES.iter().zip(pins.split(',')).collect::<std::collections::BTreeMap<_,_>>(),
        });
        Ok(Self {
            root,
            _files: files,
            compatibility,
        })
    }
}

// One child and its owned fixture windows die with the job if the owner exits.
struct Actor {
    _job: OwnedHandle,
    child: Child,
    input: ChildStdin,
    output: Receiver<Vec<u8>>,
}
impl Actor {
    fn open(kit: &Kit, root: &Directory, mode: &str) -> Result<Self> {
        let mut child = Command::new(kit.root.path.join(FILES[0]))
            .arg(mode)
            .arg(kit.root.path.join(FILES[3]))
            .arg(&root.path)
            .current_dir(&root.path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let job = match uia_actions::session::contain(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        let input = child.stdin.take().ok_or("missing owned input")?;
        let mut out = BufReader::new(child.stdout.take().ok_or("missing owned output")?);
        let (send, output) = mpsc::sync_channel(1);
        thread::spawn(move || loop {
            let mut line = Vec::new();
            if (&mut out).take(1025).read_until(b'\n', &mut line).is_err()
                || line.len() > 1024
                || line.last() != Some(&b'\n')
                || send.send(line).is_err()
            {
                break;
            }
        });
        let mut actor = Self {
            _job: job,
            child,
            input,
            output,
        };
        let ready: serde_json::Value = actor.receive(110)?;
        if ready != json!({"ready":true}) {
            return Err("missing visible exercise consent".into());
        }
        Ok(actor)
    }
    fn check(&mut self) -> Result<()> {
        if self.child.try_wait()?.is_some()
            || task_integrity::cancelled()
            || task_integrity::guard_cancelled()
        {
            return Err("owned Replay session lost".into());
        }
        Ok(())
    }
    fn receive<T: DeserializeOwned>(&mut self, seconds: u64) -> Result<T> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(seconds) {
            self.check()?;
            match self.output.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => return Ok(serde_json::from_slice(&line)?),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
        Err("owned Replay reply unavailable".into())
    }
    fn close(mut self) -> Result<()> {
        writeln!(self.input, "finish")?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if let Some(status) = self.child.try_wait()? {
                if status.success() {
                    return Ok(());
                }
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err("owned Replay host did not finish cleanly".into())
    }
}

fn tick(start: Instant) -> u64 {
    start.elapsed().as_micros() as u64
}

pub(super) fn observe(apps: &Directory, scope: &str, start: Instant) -> Result<Read> {
    let path = apps.path.join(format!("{scope}.json"));
    let until = Instant::now() + Duration::from_millis(400);
    let file = loop {
        match local_files::open_for_readback(&path) {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(32) && Instant::now() < until => {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    };
    decode(file, scope, start)
}

// A closed study has no producer to wait for. A busy witness withholds
// this admission now. A later explicit lookup will check it again.
pub(super) fn read_saved(apps: &Directory, scope: &str) -> Result<Read> {
    let path = apps.path.join(format!("{scope}.json"));
    decode(
        local_files::open_for_readback(&path)?,
        scope,
        Instant::now(),
    )
}

fn decode(mut file: File, scope: &str, start: Instant) -> Result<Read> {
    if !local_files::ordinary_single_link(&file)? || file.metadata()?.len() > 1024 {
        return Err("invalid search truth channel".into());
    }
    let identity = local_files::file_identity(&file)?.parts();
    let state: State = serde_json::from_reader(&mut file)?;
    Ok(Read {
        scope: scope.to_owned(),
        environment: canonical_digest("replay.local-instance.v1", &(scope, identity))?,
        state,
        tick: tick(start),
    })
}

fn exercise(ledger: &mut Ledger, apps: &Directory, mut actor: Actor) -> Result<()> {
    let start = Instant::now();
    while let Some(scope) = ledger.next_scope()? {
        let id = scope.id()?;
        let app = match scope.app {
            App::Forms | App::WindowsFind => "forms",
            App::Wpf => "wpf",
        };
        let mode = match scope.phase {
            Phase::Demonstrate => "show",
            Phase::Teach => "teach",
            Phase::Adapt => "adapt",
            Phase::Retain => "retain",
            Phase::TargetCheck => "challenge",
            Phase::ReopenTarget | Phase::ReopenSource => "recall",
            Phase::NativeFind => "native",
            Phase::Stale => "stale",
            Phase::Stop => "stop",
            Phase::Revert => "revert",
            Phase::Source => "replay",
        };
        actor.check()?;
        if apps.path.join(format!("{id}.json")).try_exists()? {
            return Err("reused window generation".into());
        }
        writeln!(
            actor.input,
            "{id} {app} {mode} {} {}",
            scope.goal, scope.revision
        )?;
        let offer: Offer = actor.receive(25)?;
        let before = observe(apps, &id, start)?;
        let choice = Choice::reserve(scope, offer, before, tick(start))?;
        ledger.reserve(&choice)?;
        let selection = choice.id()?;
        actor.check()?;
        if !choice.dispatchable_at(tick(start)) {
            return Err("selection expired".into());
        }
        writeln!(actor.input, "{id} {selection}")?;
        let reply: Reply = actor.receive(30)?;
        let after = observe(apps, &id, start)?;
        actor.check()?;
        let effect = choice.settle(reply, after, task_integrity::cancelled())?;
        let status = format!(
            "Replay {} {:?} {:?} {}",
            effect.scope.generation, effect.scope.app, effect.scope.phase, effect.disposition
        );
        ledger.finish(effect)?;
        eprintln!("{status}");
    }
    actor.close()?;
    if task_integrity::cancelled() || task_integrity::guard_cancelled() {
        return Err("owned Replay cancelled before completion".into());
    }
    let profile = if ledger.archive_requested() {
        Some(sha256(&profile(apps)?))
    } else {
        None
    };
    if task_integrity::cancelled() || task_integrity::guard_cancelled() {
        return Err("owned Replay cancelled before archival".into());
    }
    ledger.seal(profile)
}

// Only the generated exercise's compact encrypted Apps file can travel.
// The original directory and all other operator data stay outside the new host.
pub(super) fn profile(apps: &Directory) -> Result<Vec<u8>> {
    let dir = Directory::owned_parent(&apps.path.join("presets"))?;
    let mut file = local_files::open_for_readback(&dir.path.join(PROFILE))?;
    let size = file.metadata()?.len();
    if !local_files::ordinary_single_link(&file)? || !(1..=16_384).contains(&size) {
        return Err("invalid Replay exercise store".into());
    }
    let mut bytes = vec![0; size as usize];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn fresh(path: &Path) -> Result<Directory> {
    let (parent, normalized) = local_files::target(path)?;
    if path != normalized {
        return Err("expected a fresh local path".into());
    }
    let mut dir = parent.create_child(path.file_name().and_then(|v| v.to_str()).ok_or(USAGE)?)?;
    dir.finish_child_setup()?;
    Ok(dir)
}

pub(super) fn run(args: &[&str]) -> Result<()> {
    if let ["inspect", directory] = args {
        println!("{}", super::history::inspect(Path::new(directory))?);
        return Ok(());
    }
    if let ["choices", kit, studies @ ..] = args {
        let kit = Kit::open(Path::new(kit))?;
        println!("{}", super::history::choices(studies, &kit.id()?)?);
        return Ok(());
    }
    if let ["registry", library] = args {
        let root = Path::new(library);
        let kit = Kit::open(&root.join("kit"))?;
        println!("{}", Registry::read(root, &kit.id()?)?.catalog()?);
        return Ok(());
    }
    let (cmd, package, directory, input, flags) = match args {
        ["teach", library, "--allow-owned-input", flags @ ..] => (
            "teach",
            *library,
            next_path(Path::new(library))?,
            "demonstrate",
            flags,
        ),
        [cmd, package, directory, input, "--allow-owned-input", flags @ ..]
            if matches!(*cmd, "apply" | "recall" | "qualify") =>
        {
            (
                *cmd,
                *package,
                Path::new(directory).to_owned(),
                *input,
                flags,
            )
        }
        _ => return Err(USAGE.into()),
    };
    let (flags, expected) = match flags {
        [rest @ .., "--expect-capsule", id] if matches!(cmd, "apply" | "recall") => {
            (rest, Some(*id))
        }
        _ => (flags, None),
    };
    if flags.iter().any(|f| {
        !matches!(
            (cmd, *f),
            ("qualify", "--learn" | "--admit-preview" | "--controls")
                | ("teach", "--learn")
                | ("recall" | "apply", "--windows-find")
        )
    }) || flags.iter().collect::<std::collections::HashSet<_>>().len() != flags.len()
        || std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_some()
        || std::env::var_os("REFLEXCORE_GUARD_MANIFEST").is_some()
    {
        return Err(USAGE.into());
    }
    let base = Path::new(package);
    let kit = match cmd {
        "teach" | "apply" => Kit::open(&base.join("kit"))?,
        "qualify" | "recall" => Kit::open(base)?,
        _ => return Err(USAGE.into()),
    };
    let compatibility = kit.id()?;
    let (task, mode, archive) = match cmd {
        "apply" | "recall" => {
            let (rule, bytes) = if cmd == "apply" {
                let goal = match input {
                    "match-case" => 1,
                    "whole-word" => 2,
                    _ => return Err(USAGE.into()),
                };
                Registry::read(base, &compatibility)?.select(goal, expected)?
            } else {
                super::history::for_recall(Path::new(input), &compatibility, expected)?
            };
            let windows_find = flags.contains(&"--windows-find");
            let mode = match (rule.goal, windows_find) {
                (1, false) => "--recall-case",
                (2, false) => "--recall-word",
                (1, true) => "--recall-case-windows",
                (2, true) => "--recall-word-windows",
                _ => return Err("unknown recall lesson".into()),
            };
            (Task::Recall { rule, windows_find }, mode, Some(bytes))
        }
        "qualify" | "teach" => {
            let goal = match input {
                "demonstrate" => 0,
                "match-case" => 1,
                "whole-word" => 2,
                _ => return Err(USAGE.into()),
            };
            (
                Task::Qualify {
                    goal,
                    learn: flags.contains(&"--learn"),
                    admit: cmd == "teach" || flags.contains(&"--admit-preview"),
                    controls: flags.contains(&"--controls"),
                },
                "--decision",
                None,
            )
        }
        _ => return Err(USAGE.into()),
    };
    let root = fresh(&directory)?;
    let apps = fresh(&root.path.join("apps"))?;
    if let Some(bytes) = archive {
        let presets = fresh(&apps.path.join("presets"))?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(presets.path.join(PROFILE))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    let db_path = root.path.join("experience.sqlite3");
    let _guard = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&db_path)?;
    let db = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    let session = sha256(task_integrity::run_id().as_bytes());
    let run = sha256(task_integrity::run_id().as_bytes());
    db.execute(KIT_TABLE, [])?;
    db.execute(
        "INSERT INTO compatibility VALUES(?1,?2)",
        [&compatibility, &kit.compatibility.to_string()],
    )?;
    let mut ledger = Ledger::new(db, session, run, compatibility, task)?;
    let actor = Actor::open(&kit, &apps, mode)?;
    let outcome = exercise(&mut ledger, &apps, actor);
    let review = if outcome.is_err() {
        ledger.interrupt_and_review(&apps)?
    } else {
        None
    };
    let mut report = ledger.report()?;
    if let Some(note) = review {
        eprintln!("{}", note.message());
        report["interruption"] = json!(note);
    } else if outcome.is_err() && report["interrupted_or_pending"] != 0 {
        eprintln!("Replay interrupted. Readback unavailable. No retry.");
    }
    println!("{report}");
    outcome
}
