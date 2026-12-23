use super::saved_text::{self, Adapter, Binding, Evidence};
use crate::local_files::StagedFile as Staging;
use crate::{local_files, task_integrity, Result};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Port {
    Document,
    LiveText,
    Derived,
    Checked,
}
#[derive(Clone, Copy)]
struct Step {
    id: &'static str,
    version: u8,
    from: Option<usize>,
    input: Option<Port>,
    output: Port,
    permissions: u8,
}
const CREATE: u8 = 1;
const READ: u8 = 2;
const CONSUME: u8 = 4;
const DERIVE: u8 = 8;
const PUBLISH: u8 = 16;
// Matches the editor producer selected by -UnicodeFixture.
const NOTEPAD_COMPOSITION_TEXT: &str = "ReflexCore \u{416}\u{3a9}\u{1f600}";
const GRAPH: [Step; 4] = [
    Step {
        id: "editor.create_document",
        version: 1,
        from: None,
        input: None,
        output: Port::Document,
        permissions: CREATE,
    },
    Step {
        id: saved_text::ID,
        version: 1,
        from: Some(0),
        input: Some(Port::Document),
        output: Port::LiveText,
        permissions: READ,
    },
    Step {
        id: "artifact.derive_text",
        version: 1,
        from: Some(1),
        input: Some(Port::LiveText),
        output: Port::Derived,
        permissions: CONSUME | DERIVE,
    },
    Step {
        id: "artifact.verify_derived",
        version: 1,
        from: Some(2),
        input: Some(Port::Derived),
        output: Port::Checked,
        permissions: READ | PUBLISH,
    },
];
const CHAIN: [Step; 6] = [
    GRAPH[0],
    GRAPH[1],
    GRAPH[2],
    GRAPH[3],
    Step {
        from: Some(3),
        input: Some(Port::Checked),
        ..GRAPH[2]
    },
    Step {
        from: Some(4),
        ..GRAPH[3]
    },
];
fn preflight(graph: &[Step], grants: u8) -> Result<()> {
    if !(2..=8).contains(&graph.len()) || graph.last().map(|s| s.output) != Some(Port::Checked) {
        return Err("Invalid terminal port or size".into());
    }
    for (i, s) in graph.iter().enumerate() {
        let registered = GRAPH
            .iter()
            .find(|r| r.id == s.id && r.version == s.version)
            .ok_or("Unknown skill or version")?;
        let snapshot_input = registered.output == Port::Derived && s.input == Some(Port::Checked);
        if s.output != registered.output
            || (!snapshot_input && s.input != registered.input)
            || s.permissions != registered.permissions
            || grants & s.permissions != s.permissions
            || s.from != i.checked_sub(1)
            || s.input != i.checked_sub(1).map(|j| graph[j].output)
        {
            return Err("Incompatible or unauthorized skill edge".into());
        }
    }
    Ok(())
}
pub(crate) const COPY_GOAL_ID: &str = "editor.derive_copy";
pub(crate) const COPY_START: &str = "new_owned_fixture";
pub(crate) const COPY_TARGET: &str = "checked_derived_copy";
pub(crate) const COPY_STEP_COUNT: usize = GRAPH.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CopyCapabilities(u8);

impl CopyCapabilities {
    pub(crate) const OWNED_WINFORMS_PREVIEW: Self = Self(CREATE | READ | CONSUME | DERIVE | PUBLISH);
    pub(crate) const VERIFY_ONLY: Self = Self(READ);

    pub(crate) fn includes(self, required: Self) -> bool {
        self.0 & required.0 == required.0
    }
}

impl serde::Serialize for CopyCapabilities {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq([
            (CREATE, "create"), (READ, "verify"), (CONSUME, "consume"),
            (DERIVE, "derive"), (PUBLISH, "publish"),
        ].into_iter().filter_map(|(capability, label)| (self.0 & capability != 0).then_some(label)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct CopyEdge {
    pub id: &'static str,
    pub version: u8,
    pub from: &'static str,
    pub to: &'static str,
    pub requires: CopyCapabilities,
}

pub(crate) fn preview_copy(capabilities: CopyCapabilities) -> Result<[CopyEdge; COPY_STEP_COUNT]> {
    preflight(&GRAPH, capabilities.0)?;
    saved_text::bind(saved_text::ID, u32::from(GRAPH[1].version), Adapter::Winforms, true)?;
    let port = |state| match state {
        Port::Document => "owned_document",
        Port::LiveText => "verified_live_text",
        Port::Derived => "derived_document",
        Port::Checked => COPY_TARGET,
    };
    Ok(GRAPH.map(|step| CopyEdge {
        id: step.id,
        version: step.version,
        from: step.input.map_or(COPY_START, port),
        to: port(step.output),
        requires: CopyCapabilities(step.permissions),
    }))
}

pub(crate) fn catalog() -> Vec<serde_json::Value> {
    [(COPY_GOAL_ID,&GRAPH[..]),("editor.derive_chain",&CHAIN[..])].into_iter().map(|(id,steps)|
        serde_json::json!({"id":id,"version":1,"submission":"studio_approval","adapters":["winforms","winforms-background","notepad"],
            "permissions":["create","verify","consume","derive","publish"],
            "outputs":steps.iter().filter(|s|s.output==Port::Checked).count(),
            "steps":steps.iter().map(|s|serde_json::json!({"skill":s.id,"version":s.version,"depends_on":s.from,
                "input":s.input.map(|p|format!("{p:?}")),"output":format!("{:?}",s.output)})).collect::<Vec<_>>()})
    ).collect()
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Boundary {
    Launch,
    EditorAction,
    SourceVerified,
    StageCreate,
    StageWrite,
    Sync,
    Readback,
    Publish,
    Published,
    Terminal,
}

// Present only for approved queue jobs. Keep identifiers and paths out of
// the receipt. Each seal commits to one slot in this exact attempt.
struct QueueEvidence {
    progress: PathBuf,
    attempt: String,
    digest: String,
    spent: std::fs::File,
}

impl QueueEvidence {
    // Persist the intended identity before the rename. A prepared copy is
    // never counted as published. Recovery must inspect the destination.
    fn prepare(&self, file: &std::fs::File, ordinal: u8, bytes: &[u8]) -> Result<()> {
        let seal = self
            .seal(file, ordinal, bytes)
            .unwrap_or_else(|| "-".into());
        let mut marker = &self.spent;
        writeln!(
            marker,
            "out1 {} {} {ordinal} {seal}",
            self.attempt, self.digest
        )?;
        marker.sync_all()?;
        Ok(())
    }

    fn seal(&self, file: &std::fs::File, ordinal: u8, bytes: &[u8]) -> Option<String> {
        use sha2::{Digest, Sha256};
        use std::os::windows::fs::MetadataExt;

        let (volume, id) = local_files::file_identity(file).ok()?.parts();
        let birth = file.metadata().ok()?.creation_time();
        if id == [0; 16] || birth == 0 {
            return None;
        }
        let prefix = format!(
            "reflexcore.output.v1\n{}\n{}\n{ordinal}\n",
            self.digest, self.attempt
        );
        let object = Sha256::new()
            .chain_update(prefix.as_bytes())
            .chain_update(volume.to_le_bytes())
            .chain_update(id)
            .chain_update(birth.to_le_bytes())
            .finalize();
        let content = Sha256::new()
            .chain_update(object)
            .chain_update(bytes)
            .finalize();
        Some(format!("{object:x}{content:x}"))
    }
}

pub(crate) struct Plan {
    queue: Option<QueueEvidence>,
    graph: &'static [Step],
    second: Option<(PathBuf, String)>,
    stop_path: PathBuf,
    published: std::cell::Cell<u8>,
    #[cfg(test)]
    probe: Option<Box<dyn Fn(Boundary)>>,
    binding: &'static Binding,
    adapter: Adapter,
    grants: u8,
    deadline: Instant,
    started: std::time::SystemTime,
    _scope: local_files::Directory,
    output: PathBuf,
    suffix: String,
}
impl Plan {
    fn boundary(&self, _at: Boundary, index: usize) -> Result<()> {
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe(_at);
        }
        self.check(index)
    }
    pub(crate) fn check_editor(&self) -> Result<()> {
        self.boundary(Boundary::EditorAction, 0)
    }
    fn progress(&self, index: usize) -> Result<()> {
        if let Some(queue) = &self.queue {
            let path = &queue.progress;
            let tmp = path.with_extension("progress.tmp");
            std::fs::write(
                &tmp,
                format!("{}\n{}\n{}", queue.attempt, index + 1, self.graph[index].id),
            )?;
            std::fs::rename(tmp, path)?;
        }
        Ok(())
    }
    fn check(&self, index: usize) -> Result<()> {
        task_integrity::check_cancel()?;
        check_stop_since(&self.stop_path, self.started)?;
        if Instant::now() >= self.deadline
            || self.grants & self.graph[index].permissions != self.graph[index].permissions
        {
            return Err("Composition deadline or permission rejected".into());
        }
        Ok(())
    }
    pub(crate) fn finish<'a>(&self, run: &'a str, text: &str) -> Result<Evidence<'a>> {
        #[cfg(feature = "composition-benchmark")]
        if self.manual_benchmark() {
            return self.finish_manually(run, text);
        }
        self.finish_guarded(run, text, || Ok(()))
    }

    fn finish_guarded<'a>(
        &self,
        run: &'a str,
        text: &str,
        mut before_publish: impl FnMut() -> Result<()>,
    ) -> Result<Evidence<'a>> {
        enum Value<'a> {
            Document,
            Live(saved_text::VerifiedArtifact<'a>),
            Derived(Evidence<'a>, Staging, (u32, u32, u32), String),
            Checked(Evidence<'a>, String),
        }
        let mut value = Value::Document;
        let mut outputs = std::iter::once((&self.output, &self.suffix))
            .chain(self.second.iter().map(|(p, s)| (p, s)));
        let mut dest = &self.output;
        for (index, step) in self.graph.iter().enumerate().skip(1) {
            self.check(index)?;
            self.progress(index)?;
            value = match (step.output, value) {
                (Port::LiveText, Value::Document) => Value::Live(self.binding.artifact(run, text)?),
                (Port::Derived, input) => {
                    let (proof, mut expected) = match input {
                        Value::Live(source) => {
                            self.boundary(Boundary::SourceVerified, index)?;
                            let (proof, bytes) = source.consume(run, self.adapter)?;
                            if !self.binding.matches_snapshot(&bytes, text) {
                                return Err("Snapshot invalidated".into());
                            }
                            (proof, text.to_owned())
                        }
                        Value::Checked(proof, verified_text) => (proof, verified_text),
                        _ => return Err("Missing verified source".into()),
                    };
                    let (path, suffix) = outputs.next().ok_or("Output budget exhausted")?;
                    dest = path;
                    expected.push_str(suffix);
                    self.check(index)?;
                    let (writer, identity) = self.create(index, &expected)?;
                    Value::Derived(proof, writer, identity, expected)
                }
                (Port::Checked, Value::Derived(proof, writer, identity, expected)) => {
                    let snapshot =
                        self.publish_checked(index, dest, writer, identity, &expected, &mut before_publish)?;
                    Value::Checked(proof, snapshot)
                }
                _ => return Err("Invalid skill input".into()),
            };
        }
        match value {
            Value::Checked(proof, _) => Ok(proof),
            _ => Err("Incomplete composition".into()),
        }
    }
    fn publish_checked(
        &self,
        index: usize,
        destination: &Path,
        mut writer: Staging,
        identity: (u32, u32, u32),
        expected: &str,
        before_publish: impl FnOnce() -> Result<()>,
    ) -> Result<String> {
        self.verify_output(index, &writer.path, identity, expected)?;
        if let Some(queue) = &self.queue {
            queue.prepare(&writer.file, self.published.get() + 1, expected.as_bytes())?;
            self.check(index)?;
        }
        before_publish()?;
        self.boundary(Boundary::Publish, index)?;
        writer.publish(destination).map_err(|_| "Exclusive publication failed")?;
        self.published.set(self.published.get() + 1);
        self.boundary(Boundary::Published, index)?;
        let snapshot = self.verify_output(index, destination, identity, expected)?;
        self.check(index)?;
        Ok(snapshot)
    }

    #[cfg(feature = "composition-benchmark")]
    fn manual_benchmark(&self) -> bool {
        self.adapter == Adapter::Winforms
            && self.queue.is_none()
            && self.second.is_some()
            && std::env::var_os("REFLEXCORE_COMPOSITION_BENCH").as_deref() == Some(std::ffi::OsStr::new("manual"))
    }

    #[cfg(feature = "composition-benchmark")]
    fn finish_manually<'a>(&self, run: &'a str, text: &str) -> Result<Evidence<'a>> {
        let (second_path, second_suffix) = self.second.as_ref().ok_or("Missing second output")?;
        self.check(1)?;
        let source = self.binding.artifact(run, text)?;
        self.boundary(Boundary::SourceVerified, 2)?;
        let (proof, bytes) = source.consume(run, self.adapter)?;
        if !self.binding.matches_snapshot(&bytes, text) {
            return Err("Snapshot invalidated".into());
        }
        let first = format!("{text}{}", self.suffix);
        self.check(2)?;
        let (first_stage, first_id) = self.create(2, &first)?;
        self.check(3)?;
        let intermediate =
            self.publish_checked(3, &self.output, first_stage, first_id, &first, || Ok(()))?;
        let second = format!("{intermediate}{second_suffix}");
        self.check(4)?;
        let (second_stage, second_id) = self.create(4, &second)?;
        self.check(5)?;
        self.publish_checked(5, second_path, second_stage, second_id, &second, || Ok(()))?;
        Ok(proof)
    }

    fn create(&self, index: usize, expected: &str) -> Result<(Staging, (u32, u32, u32))> {
        let path = self
            .output
            .with_file_name(format!(".reflex-{}.tmp", task_integrity::run_id()));
        self.boundary(Boundary::StageCreate, index)?;
        let mut writer = Staging::create(path)
            .map_err(|_| "Exclusive derived creation failed")?;
        let identity = saved_text::file_identity(&writer.file)?;
        self.check(index)?;
        for chunk in expected.as_bytes().chunks(1024) {
            self.check(index)?;
            writer
                .file
                .write_all(chunk)
                .map_err(|_| "Derived write uncertain")?;
            self.boundary(Boundary::StageWrite, index)?;
        }
        self.boundary(Boundary::Sync, index)?;
        writer
            .file
            .sync_all()
            .map_err(|_| "Derived sync uncertain")?;
        Ok((writer, identity))
    }
    fn verify_output(
        &self,
        index: usize,
        path: &Path,
        identity: (u32, u32, u32),
        expected: &str,
    ) -> Result<String> {
        let reader =
            local_files::open(path, true, 7).map_err(|_| "Derived readback unavailable")?;
        self.boundary(Boundary::Readback, index)?;
        let mut observed = Vec::new();
        if saved_text::file_identity(&reader)? != identity {
            return Err("Derived identity changed".into());
        }
        reader
            .take(8193)
            .read_to_end(&mut observed)
            .map_err(|_| "Derived readback failed")?;
        if observed != expected.as_bytes() {
            return Err("Derived contents differ".into());
        }
        Ok(String::from_utf8(observed).map_err(|_| "Invalid derived encoding")?)
    }
}
const OWNED_COPY_NAME: &str = "focused-copy.txt";
const OWNED_COPY_SUFFIX: &str = "\nIndependent copy";

fn check_stop_since(path: &Path, started: std::time::SystemTime) -> Result<()> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.modified()? >= started => Err(task_integrity::Fault::Cancelled.into()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err("Stop state unavailable".into()),
        _ => Ok(()),
    }
}

pub(crate) fn check_global_stop_since(started: std::time::SystemTime) -> Result<()> {
    check_stop_since(Path::new("data/bridge/global-stop.signal"), started)
}

#[derive(Default, serde::Serialize)]
pub(crate) struct OwnedCopyReceipt {
    published_outputs: u8,
    verified: bool,
    completed_steps: u8,
    fixture_run: Option<String>,
    elapsed_us: u64,
}

pub(crate) fn execute_owned_copy(
    run: &str,
    expected: &str,
    source_identity: local_files::FileIdentity,
    started: std::time::SystemTime,
    deadline: Instant,
    receipt: &mut OwnedCopyReceipt,
    before_publish: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let at = Instant::now();
    if std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_some() {
        return Err("Direct owned fixture required".into());
    }
    let adapter = Adapter::Winforms;
    let grants = CopyCapabilities::OWNED_WINFORMS_PREVIEW.0;
    preflight(&GRAPH, grants)?;
    let source = saved_text::winforms_folder(run)?.join("saved.txt");
    let (scope, output) = local_files::target(&source.with_file_name(OWNED_COPY_NAME))?;
    scope.require_ntfs()?;
    // Deny replacement or writes until the composed effect and final source
    // readback are complete. The model never supplies a path or text.
    let source_pin = local_files::open(&source, true, 1)?;
    if local_files::file_identity(&source_pin)? != source_identity {
        return Err(task_integrity::Fault::PreconditionFailed.into());
    }
    if output.try_exists()? {
        return Err("Owned copy already exists".into());
    }
    let binding = saved_text::bind(saved_text::ID, 1, adapter, true)?;
    let plan = Plan {
        queue: None,
        graph: &GRAPH,
        second: None,
        stop_path: "data/bridge/global-stop.signal".into(),
        published: 0.into(),
        #[cfg(test)]
        probe: None,
        binding,
        adapter,
        grants,
        deadline,
        started,
        _scope: scope,
        output,
        suffix: OWNED_COPY_SUFFIX.into(),
    };
    receipt.fixture_run = Some(run.into());
    let mut before_publish = Some(before_publish);
    let result = plan.finish_guarded(run, expected, || {
        before_publish.take().ok_or("Owned effect already attempted")?()
    });
    receipt.published_outputs = plan.published.get();
    receipt.elapsed_us = at.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
    result?;
    binding.verify_winforms(run, expected)?;
    receipt.verified = true;
    receipt.completed_steps = COPY_STEP_COUNT as u8;
    Ok(())
}

#[cfg(test)]
#[test]
fn guarded_owned_copy_keeps_source_and_refuses_publication() {
    let run = task_integrity::run_id();
    let folder = saved_text::winforms_folder(&run).unwrap();
    let source = folder.join("saved.txt");
    let output = folder.join(OWNED_COPY_NAME);
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(&source, "Owned text").unwrap();
    let mut receipt = OwnedCopyReceipt::default();
    let refused = execute_owned_copy(
        &run,
        "Owned text",
        local_files::file_identity(&std::fs::File::open(&source).unwrap()).unwrap(),
        std::time::SystemTime::now(),
        Instant::now() + Duration::from_secs(5),
        &mut receipt,
        || Err(task_integrity::Fault::Cancelled.into()),
    );
    let wrote = output.exists();
    let original = std::fs::read_to_string(&source).unwrap();
    std::fs::remove_file(source).unwrap();
    std::fs::remove_dir(&folder).unwrap();
    assert!(matches!(
        refused.unwrap_err().downcast_ref::<task_integrity::Fault>(),
        Some(task_integrity::Fault::Cancelled)
    ));
    assert!(!wrote);
    assert_eq!(receipt.published_outputs, 0);
    assert_eq!(original, "Owned text");
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    task: String,
    attempt: String,
    digest: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    goal: String,
    editor: String,
    destination: String,
    suffix: String,
    second_destination: Option<String>,
    second_suffix: Option<String>,
}
fn private_bytes(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let file =
        local_files::open_for_readback(path).map_err(|_| "Private authorization unavailable")?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("Oversized authorization".into());
    }
    Ok(bytes)
}
pub(crate) fn claimed() -> Result<()> {
    use sha2::{Digest, Sha256};
    let id = task_integrity::task_id().ok_or("Missing queue task")?;
    let root = std::env::current_dir()?;
    let running = root.join("data/bridge/running");
    let manifest = private_bytes(&running.join(format!("{id}.job")), 256)?;
    if std::str::from_utf8(&manifest)?.lines().collect::<Vec<_>>() != ["REVIEW", "compose-text.ps1"]
    {
        return Err("Invalid claim manifest".into());
    }
    let claim: Claim = serde_json::from_slice(&private_bytes(
        &running.join(format!("{id}.claim.json")),
        1024,
    )?)?;
    let bytes = private_bytes(&root.join(format!("data/private/handoff/{id}.json")), 24576)?;
    let digest = format!(
        "{:x}",
        Sha256::new()
            .chain_update(id.as_bytes())
            .chain_update(b"\n")
            .chain_update(&bytes)
            .finalize()
    );
    if claim.task != id
        || claim.digest != digest
        || private_bytes(
            &root.join(format!("data/bridge/queue-requests/{id}.approve")),
            64,
        )? != digest.as_bytes()
    {
        return Err("Request differs from approval".into());
    }
    let r: Request = serde_json::from_slice(&bytes)?;
    let length = if r.editor == "notepad" { 32 } else { 56 };
    if claim.attempt.len() != length
        || !claim
            .attempt
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || r.version != 1
    {
        return Err("Incompatible attempt".into());
    }
    let mut args = vec![r.editor, r.destination, r.suffix];
    match (r.goal.as_str(), r.second_destination, r.second_suffix) {
        ("editor.derive_copy", None, None) => {}
        ("editor.derive_chain", Some(p), Some(s)) => args.extend(["--then".into(), p, s]),
        _ => return Err("Invalid approved graph".into()),
    }
    args.extend(["--create", "--verify", "--consume", "--derive", "--publish"].map(str::to_owned));
    task_integrity::check_cancel()?;
    let spent = OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(0)
        .open(running.join(format!("{id}.spent")))
        .map_err(|_| "Attempt already consumed")?;
    // Recovery may have retired the manifest while this worker was
    // waiting for the marker. Never start the editor from a stale claim.
    if private_bytes(&running.join(format!("{id}.job")), 256)? != manifest {
        return Err("Claim no longer active".into());
    }
    task_integrity::check_cancel()?;
    execute(&args, Some((&claim, spent)))
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    if std::env::var_os("REFLEXCORE_QUEUE_MANIFEST").is_some() {
        return Err("Direct operator approval required".into());
    }
    execute(args, None)
}
// Keep terminal classification identical for the persisted receipt and
// the diagnostic result. Evidence-storage errors never replace a known
// cancellation or uncertain effect, and can never turn it into success.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CompositionOutcome {
    Verified,
    Cancelled,
    Failed,
}

impl CompositionOutcome {
    fn from(result: &Result<()>) -> Self {
        match result {
            Ok(()) => Self::Verified,
            Err(error) if matches!(
                error.downcast_ref::<task_integrity::Fault>(),
                Some(task_integrity::Fault::Cancelled | task_integrity::Fault::CancelledUnknown)
            ) => Self::Cancelled,
            Err(_) => Self::Failed,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    fn reason(self) -> &'static str {
        match self {
            Self::Verified => "verified_goal",
            Self::Cancelled => "cancelled_effect_unknown",
            Self::Failed => "process_failed",
        }
    }
}

fn record_composition_result(execution: Result<()>, receipt: Result<()>) -> Result<()> {
    task_integrity::with_evidence(execution, receipt, "Composition receipt")
}

fn execute(args: &[String], request: Option<(&Claim, std::fs::File)>) -> Result<()> {
    let [app, output, suffix, flags @ ..] = args else {
        return Err("Expected editor, output, suffix and permissions".into());
    };
    let (adapter, background) = match app.as_str() {
        "notepad" => (Adapter::Notepad, false),
        "winforms" => (Adapter::Winforms, false),
        "winforms-background" => (Adapter::Winforms, true),
        _ => return Err("Unsupported editor".into()),
    };
    let (second, flags) = match flags {
        [then, path, value, rest @ ..] if then == "--then" => {
            (Some((Path::new(path), value)), rest)
        }
        _ => (None, flags),
    };
    let graph: &[Step] = if second.is_some() { &CHAIN } else { &GRAPH };
    let mut grants = 0;
    for flag in flags {
        grants |= match flag.as_str() {
            "--create" => CREATE,
            "--verify" => READ,
            "--consume" => CONSUME,
            "--derive" => DERIVE,
            "--publish" => PUBLISH,
            _ => return Err("Unknown permission".into()),
        };
    }
    preflight(graph, grants)?;
    let binding = saved_text::bind(saved_text::ID, 1, adapter, background)?;
    if suffix.is_empty() || suffix.len() > 4096 {
        return Err("Invalid suffix size".into());
    }
    let (scope, output) =
        local_files::target(Path::new(output)).map_err(|_| "Unsupported output scope")?;
    if output.try_exists().map_err(|_| "Output unavailable")? {
        return Err("Output already exists".into());
    }
    scope.require_ntfs()?;
    let second = if let Some((path, value)) = second {
        let (_pin, path) = local_files::target(path).map_err(|_| "Invalid second destination")?;
        if value.is_empty()
            || value.len() + suffix.len() > 4096
            || path.parent() != output.parent()
            || path.try_exists()?
            || path.to_string_lossy().to_uppercase() == output.to_string_lossy().to_uppercase()
        {
            return Err("Invalid second destination or budget".into());
        }
        Some((path, value.clone()))
    } else {
        None
    };
    let claim = request.as_ref().map(|(claim, _)| *claim);
    let plan = Plan {
        queue: request.map(|(c, spent)| QueueEvidence {
            progress: PathBuf::from(format!("data/bridge/running/{}.progress", c.task)),
            attempt: c.attempt.clone(),
            digest: c.digest.clone(),
            spent,
        }),
        graph,
        second,
        stop_path: "data/bridge/global-stop.signal".into(),
        published: 0.into(),
        #[cfg(test)]
        probe: None,
        binding,
        adapter,
        grants,
        started: std::time::SystemTime::now(),
        deadline: Instant::now() + Duration::from_secs(60),
        _scope: scope,
        output,
        suffix: suffix.clone(),
    };
    let mut run = claim
        .map(|c| c.attempt.clone())
        .unwrap_or_else(task_integrity::run_id);
    let execution = (|| -> Result<()> {
        plan.boundary(Boundary::Launch, 0)?;
        plan.progress(0)?;
        if adapter == Adapter::Winforms {
            crate::flow::verified_demo(background, &run, Some(&plan))?;
        } else {
            // Keep the counter and PID from the run nonce.
            if claim.is_none() {
                run = run[24..].to_owned();
            }
            let ps = std::env::var_os("SystemRoot").ok_or("Windows unavailable")?;
            let mut worker = Command::new(
                PathBuf::from(ps).join("System32/WindowsPowerShell/v1.0/powershell.exe"),
            )
            .args([
                "-NoProfile",
                "-File",
                "tools/ReflexCore-VisionLoop.ps1",
                "-Action",
                "DemoNotepad",
                "-TestFixture",
                "-AllowInput",
                "-UnicodeFixture",
                "-CompositionRun",
                &run,
            ])
            .stdout(Stdio::null())
            .spawn()
            .map_err(|_| "Editor startup failed")?;
            loop {
                if let Err(e) = plan.check(0) {
                    let _ = worker.kill();
                    let _ = worker.wait();
                    return Err(e);
                }
                if let Some(status) = worker.try_wait()? {
                    if !status.success() {
                        return Err("Editor failed".into());
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            plan.finish(&run, NOTEPAD_COMPOSITION_TEXT)?;
        }
        plan.boundary(Boundary::Terminal, graph.len() - 1)
    })();
    let execution = if let Some(c) = claim {
        let outcome = CompositionOutcome::from(&execution);
        let record = serde_json::json!({"schema":"reflexcore.task.receipt.v1","task_id":c.task,"run_id":c.attempt,
            "stage":"composition","goal":if plan.second.is_some(){"editor.derive_chain"}else{"editor.derive_copy"},
            "version":1,"editor":app,"outcome":outcome.label(),"verification":if execution.is_ok(){"verified"}else{"unknown"},
            "reason":outcome.reason(),
            "completed_steps":if execution.is_ok(){Some(graph.len())}else{None},"published_outputs":plan.published.get()});
        let recorded = task_integrity::publish_receipt(&c.task, &c.attempt, &record);
        record_composition_result(execution, recorded)
    } else {
        execution
    };
    let outcome = CompositionOutcome::from(&execution);
    if let Err(error) = execution {
        println!(
            "{}",
            serde_json::json!({"schema":"reflexcore.composed_goal.v1","run_id":run,"goal":if plan.second.is_some(){"editor.derive_chain"}else{"editor.derive_copy"},"version":1,"adapter":adapter,"outcome":outcome.label(),"published_outputs":plan.published.get(),"derived_effect":if plan.published.get()>0{"published"}else{"not_published"}})
        );
        return Err(error);
    }
    let receipt = serde_json::json!({"schema":"reflexcore.composed_goal.v1","goal":if plan.second.is_some(){"editor.derive_chain"}else{"editor.derive_copy"},"version":1,"run_id":run,"adapter":adapter,"outcome":"verified","published_outputs":plan.published.get(),"steps":graph.iter().map(|s|(s.id,s.version)).collect::<Vec<_>>() });
    #[cfg(feature = "composition-benchmark")]
    let receipt = {
        let mut receipt = receipt;
        receipt["orchestration"] = serde_json::json!(if plan.manual_benchmark() { "manual" } else { "graph" });
        receipt
    };
    println!("{receipt}");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_receipt_preserves_cancelled_or_unknown_effect_but_blocks_success() {
        let storage = || Err(std::io::Error::other("receipt write failed").into());
        for fault in [
            task_integrity::Fault::Cancelled,
            task_integrity::Fault::CancelledUnknown,
            task_integrity::Fault::EffectUnknown,
        ] {
            let original: Result<()> = Err(fault.into());
            let expected = CompositionOutcome::from(&original);
            let final_result = record_composition_result(original, storage());
            assert_eq!(CompositionOutcome::from(&final_result), expected);
            assert_eq!(
                final_result.unwrap_err().downcast_ref::<task_integrity::Fault>().map(std::mem::discriminant),
                Some(std::mem::discriminant(&fault))
            );
        }
        let failed_storage = record_composition_result(Ok(()), storage());
        assert_eq!(CompositionOutcome::from(&failed_storage), CompositionOutcome::Failed);
        assert!(failed_storage.unwrap_err().downcast_ref::<std::io::Error>().is_some());
        assert_eq!(
            CompositionOutcome::from(&record_composition_result(Ok(()), Ok(()))),
            CompositionOutcome::Verified
        );
    }

    #[test]
    fn notepad_composition_uses_the_editor_fixture_codepoints() {
        let mut expected = String::from("ReflexCore ");
        expected.extend([0x0416, 0x03a9, 0x1f600].map(|point| char::from_u32(point).unwrap()));
        assert_eq!(NOTEPAD_COMPOSITION_TEXT, expected);
    }

    #[test]
    #[ignore = "paired filesystem timing on a local NTFS volume"]
    fn paired_copy_timing() {
        let mut times = [Vec::new(), Vec::new()];
        for pair in 0..32 {
            for arm in [pair % 2, 1 - pair % 2] {
                let run = task_integrity::run_id();
                let root = saved_text::winforms_folder(&run).unwrap();
                std::fs::create_dir(&root).unwrap();
                std::fs::write(root.join("saved.txt"), "source").unwrap();
                let (scope, output) = local_files::target(&root.join("result.txt")).unwrap();
                let plan = Plan {
                    queue: None, graph: &GRAPH, second: None, stop_path: root.join("stop"),
                    published: 0.into(), probe: None,
                    binding: saved_text::bind(saved_text::ID, 1, Adapter::Winforms, true).unwrap(),
                    adapter: Adapter::Winforms, grants: 31, deadline: Instant::now() + Duration::from_secs(30),
                    started: std::time::SystemTime::now(), _scope: scope, output, suffix: "!".into(),
                };
                let start = Instant::now();
                if arm == 1 {
                    plan.finish(&run, "source").unwrap();
                } else {
                    plan.check(1).unwrap();
                    let artifact = plan.binding.artifact(&run, "source").unwrap();
                    plan.check(2).unwrap();
                    plan.boundary(Boundary::SourceVerified, 2).unwrap();
                    let (_proof, bytes) = artifact.consume(&run, plan.adapter).unwrap();
                    assert!(plan.binding.matches_snapshot(&bytes, "source"));
                    let expected = format!("source{}", plan.suffix);
                    plan.check(2).unwrap();
                    let (mut stage, id) = plan.create(2, &expected).unwrap();
                    plan.check(3).unwrap();
                    plan.verify_output(3, &stage.path, id, &expected).unwrap();
                    plan.boundary(Boundary::Publish, 3).unwrap();
                    stage.publish(&plan.output).unwrap();
                    plan.published.set(1);
                    plan.boundary(Boundary::Published, 3).unwrap();
                    plan.verify_output(3, &plan.output, id, &expected).unwrap();
                    plan.check(3).unwrap();
                }
                let us = start.elapsed().as_micros();
                assert_eq!(std::fs::read(&plan.output).unwrap(), b"source!");
                if pair >= 2 { times[arm].push(us); }
                drop(plan);
                for name in ["saved.txt", "result.txt"] { std::fs::remove_file(root.join(name)).unwrap(); }
                std::fs::remove_dir(root).unwrap();
            }
        }
        for (arm, values) in times.iter_mut().enumerate() {
            values.sort_unstable();
            println!("arm={arm} n=30 p50_us={} p95_us={} p99_max_us={}", values[14], values[28], values[29]);
        }
    }
    #[test]
    fn abrupt_composition_exit() {
        use Boundary::*;
        const NAME: &str = "skill_registry::composition::tests::abrupt_composition_exit";
        fn evidence(root: &Path, run: &str, spent: std::fs::File) -> QueueEvidence {
            QueueEvidence {
                progress: root.join("attempt.progress"),
                attempt: run.to_owned(),
                digest: "a".repeat(64),
                spent,
            }
        }
        if let Ok(run) = std::env::var("REFLEX_TEST_CRASH_RUN") {
            let root = saved_text::winforms_folder(&run).unwrap();
            let (scope, output) = local_files::target(&root.join("first.txt")).unwrap();
            let boundary = std::env::var("REFLEX_TEST_CRASH_BOUNDARY").unwrap();
            let seen = std::cell::Cell::new(0);
            let second = root.join("second.txt");
            let plan = Plan {
                queue: Some(evidence(
                    &root,
                    &run,
                    std::fs::File::create_new(root.join("attempt.spent")).unwrap(),
                )),
                graph: &CHAIN,
                second: Some((second, "B".into())),
                stop_path: root.join("stop"),
                published: 0.into(),
                probe: Some(Box::new(move |stage| {
                    if format!("{stage:?}") == boundary
                        || (stage == Publish && boundary == "SecondPublish" && seen.get() == 1)
                    {
                        std::process::exit(73);
                    }
                    if stage == Publish {
                        seen.set(seen.get() + 1);
                    }
                })),
                binding: saved_text::bind(saved_text::ID, 1, Adapter::Winforms, true).unwrap(),
                adapter: Adapter::Winforms,
                grants: 31,
                deadline: Instant::now() + Duration::from_secs(60),
                started: std::time::SystemTime::now(),
                _scope: scope,
                output,
                suffix: "A".into(),
            };
            plan.boundary(Launch, 0).unwrap();
            plan.check_editor().unwrap();
            std::fs::write(root.join("saved.txt"), "source").unwrap();
            plan.finish(&run, "source").unwrap();
            plan.boundary(Terminal, 5).unwrap();
            return;
        }
        for (stage, count) in [
            ("Launch", 0),
            ("EditorAction", 0),
            ("SourceVerified", 0),
            ("StageWrite", 0),
            ("Publish", 0),
            ("Published", 1),
            ("SecondPublish", 1),
            ("Terminal", 2),
            ("Recovery", 2),
        ] {
            let run = task_integrity::run_id();
            let root = saved_text::winforms_folder(&run).unwrap();
            std::fs::create_dir(&root).unwrap();
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env("REFLEX_TEST_CRASH_RUN", &run)
                .env("REFLEX_TEST_CRASH_BOUNDARY", stage)
                .stdout(Stdio::null())
                .status()
                .unwrap();
            assert_eq!(
                status.code(),
                Some(if stage == "Recovery" { 0 } else { 73 })
            );
            // The marker must survive an abrupt process exit. Preparation
            // can precede publication, including for the second output.
            let marker = root.join("attempt.spent");
            let log = std::fs::read_to_string(&marker).unwrap();
            let rows: Vec<_> = log.lines().collect();
            let prepared_count = match stage {
                "Publish" | "SecondPublish" => count + 1,
                _ => count,
            };
            assert_eq!(rows.len(), prepared_count);
            let record = evidence(&root, &run, std::fs::File::open(&marker).unwrap());
            for (index, (name, expected)) in [("first.txt", "sourceA"), ("second.txt", "sourceAB")]
                .iter()
                .enumerate()
            {
                let p = root.join(name);
                assert_eq!(p.exists(), index < count);
                if p.exists() {
                    assert_eq!(std::fs::read_to_string(&p).unwrap(), *expected);
                    let ordinal = (index + 1) as u8;
                    let file = std::fs::File::open(&p).unwrap();
                    let seal = record.seal(&file, ordinal, expected.as_bytes()).unwrap();
                    assert_eq!(
                        rows[index],
                        format!("out1 {run} {} {ordinal} {seal}", record.digest)
                    );
                }
            }
            drop(record);
            // This uniquely created directory contains only this test's fixtures.
            std::fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn stop_at_each_boundary_preserves_actual_effects() {
        use Boundary::*;
        for at in [
            Launch,
            EditorAction,
            SourceVerified,
            StageCreate,
            StageWrite,
            Sync,
            Readback,
            Publish,
            Published,
            Terminal,
        ] {
            let run = task_integrity::run_id();
            let root = saved_text::winforms_folder(&run).unwrap();
            std::fs::create_dir(&root).unwrap();
            let output = root.join("result.txt");
            let stop = root.join("stop");
            let (scope, path) = local_files::target(&output).unwrap();
            let marker = stop.clone();
            let plan = Plan {
                queue: None,
                graph: &GRAPH,
                second: None,
                stop_path: stop.clone(),
                published: 0.into(),
                probe: Some(Box::new(move |stage| {
                    if stage == at {
                        std::thread::scope(|s| {
                            s.spawn(|| std::fs::write(&marker, b"stop"))
                                .join()
                                .unwrap()
                                .unwrap()
                        });
                    }
                })),
                binding: saved_text::bind(saved_text::ID, 1, Adapter::Winforms, true).unwrap(),
                adapter: Adapter::Winforms,
                grants: 31,
                deadline: Instant::now() + Duration::from_secs(30),
                started: std::time::UNIX_EPOCH,
                _scope: scope,
                output: path,
                suffix: "!".repeat(2048),
            };
            let original = root.join("saved.txt");
            let result = (|| -> Result<()> {
                plan.boundary(Launch, 0)?;
                plan.check_editor()?;
                std::fs::write(&original, "source")?;
                plan.finish(&run, "source")?;
                plan.boundary(Terminal, 3)
            })();
            assert!(matches!(
                result.unwrap_err().downcast_ref::<task_integrity::Fault>(),
                Some(task_integrity::Fault::Cancelled)
            ));
            assert_eq!(original.exists(), !matches!(at, Launch | EditorAction));
            assert_eq!(output.exists(), matches!(at, Published | Terminal));
            assert_eq!(output.exists(), plan.published.get() > 0);
            drop(plan);
            if output.exists() {
                assert_eq!(
                    std::fs::read_to_string(&output).unwrap(),
                    format!("source{}", "!".repeat(2048))
                );
                std::fs::remove_file(output).unwrap();
            }
            if original.exists() {
                assert_eq!(std::fs::read(&original).unwrap(), b"source");
                std::fs::remove_file(original).unwrap();
            }
            std::fs::remove_file(stop).unwrap();
            std::fs::remove_dir(root).unwrap();
        }
    }
    fn output_fixture() -> (PathBuf, PathBuf, Plan) {
        let root =
            std::env::temp_dir().join(format!("reflex-compose-{}", task_integrity::run_id()));
        std::fs::create_dir(&root).unwrap();
        let output = root.join("result.txt");
        let (scope, path) = local_files::target(&output).unwrap();
        let plan = Plan {
            queue: None,
            graph: &GRAPH,
            second: None,
            stop_path: root.join("stop"),
            published: 0.into(),
            probe: None,
            binding: saved_text::bind(saved_text::ID, 1, Adapter::Winforms, true).unwrap(),
            adapter: Adapter::Winforms,
            grants: 31,
            started: std::time::SystemTime::now(),
            deadline: Instant::now() + Duration::from_secs(30),
            _scope: scope,
            output: path,
            suffix: "!".into(),
        };
        (root, output, plan)
    }

    #[test]
    fn incomplete_preparation_cannot_publish() {
        let (root, output, mut plan) = output_fixture();
        let marker = root.join("attempt.spent");
        std::fs::write(&marker, []).unwrap();
        let (stage, id) = plan.create(2, "verified").unwrap();
        let stage_path = stage.path.clone();
        let mut queue = QueueEvidence {
            progress: root.join("progress"),
            attempt: "1".repeat(56),
            digest: "a".repeat(64),
            spent: std::fs::File::open(&marker).unwrap(),
        };
        let seal =
            |q: &QueueEvidence, copy, bytes: &[u8]| q.seal(&stage.file, copy, bytes).unwrap();
        let expected = seal(&queue, 1, b"verified");
        assert_ne!(expected, seal(&queue, 2, b"verified"));
        let changed = seal(&queue, 1, b"changed");
        assert_eq!(expected[..64], changed[..64]);
        assert_ne!(expected[64..], changed[64..]);
        queue.attempt = "2".repeat(56);
        assert_ne!(expected, seal(&queue, 1, b"verified"));
        queue.attempt = "1".repeat(56);
        queue.digest = "b".repeat(64);
        assert_ne!(expected, seal(&queue, 1, b"verified"));
        // A read-only consumption marker simulates failing to record proof.
        plan.queue = Some(queue);
        assert!(plan
            .publish_checked(3, &output, stage, id, "verified", || {
                panic!("publication reached without durable evidence")
            })
            .is_err());
        assert_eq!(plan.published.get(), 0);
        assert!(!stage_path.exists() && !output.exists());
        drop(plan);
        assert!(std::fs::read(&marker).unwrap().is_empty());
        std::fs::remove_file(marker).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn competing_destination_and_recovery() {
        let (root, output, mut plan) = output_fixture();
        let (mut stage, id) = plan.create(2, "verified").unwrap();
        assert!(plan.verify_output(3, &stage.path, id, "wrong").is_err());
        // The competitor wins the destination name after staging, before rename.
        std::thread::scope(|s| {
            s.spawn(|| std::fs::write(&output, "winner"))
                .join()
                .unwrap()
                .unwrap()
        });
        assert!(stage.publish(&output).is_err());
        let staging_name = stage.path.clone();
        drop(stage);
        assert!(!staging_name.exists());
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "winner");
        std::fs::remove_file(&output).unwrap();
        let (mut fresh, id) = plan.create(2, "verified").unwrap();
        fresh.publish(&output).unwrap();
        assert!(std::fs::rename(&output, root.join("substitute")).is_err());
        assert!(plan.verify_output(3, &output, id, "wrong").is_err());
        plan.verify_output(3, &output, id, "verified").unwrap();
        plan.deadline = Instant::now();
        assert!(plan.check(3).is_err());
        drop(fresh);
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "verified");
        drop(plan);
        std::fs::remove_file(output).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn graph_rejects_missing_authority_and_invalid_edges() {
        for bit in [CREATE, READ, CONSUME, DERIVE, PUBLISH] {
            assert!(preflight(&GRAPH, 31 ^ bit).is_err())
        }
        assert!(preflight(&GRAPH, 31).is_ok());
        let mut g = GRAPH;
        g[2].from = Some(2);
        assert!(preflight(&g, 31).is_err());
        let mut g = GRAPH;
        g[3].from = Some(1);
        assert!(preflight(&g, 31).is_err());
        let mut g = GRAPH;
        g[1].version = 2;
        assert!(preflight(&g, 31).is_err());
    }
}
