//! Worktree-local recovery observations for the developer bridge.
#[path = "dev_task.rs"]
mod dev_task;
#[path = "engineering_memory.rs"]
mod engineering_memory;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const COMMON: &[&str] = &[
    "AGENTS.md",
    "Cargo.toml",
    "Cargo.lock",
    "docs/ROADMAP.md",
    "docs/engineering-knowledge.json",
    "docs/dev-context-dependencies.json",
];
const BRIDGE: &[&str] = &[
    "src/main.rs",
    "src/dev_context.rs",
    "src/dev_task.rs",
    "src/engineering_memory.rs",
    "src/repository_knowledge.rs",
    "docs/knowledge/bridge-retake.json",
    "docs/knowledge/bridge-01.json",
    "docs/knowledge/bridge-overlay.json",
    "src/bin/reflex-observer.rs",
    "src/hook_arrival.rs",
    "tools/Invoke-DevObserver.ps1",
    "tools/Record-DevHook.ps1",
    "tools/Set-DevHooks.ps1",
    "docs/CODEX-INTEGRATION.md",
];
const MCP: &[&str] = &[
    "docs/knowledge/mcp-01.json",
    "tools/ReflexCore-Mcp.cs",
    "tools/ReflexCore-Mcp.ps1",
    "tools/ReflexCore-McpLab.cs",
    "tools/ReflexCore-OracleObservationProtocol.cs",
    "tools/ReflexCore-Queue.cs",
    "ui/McpSettings.cs",
    "docs/MCP.md",
];

const UNIVERSAL: &[&str] = &[
    "docs/knowledge/universal-01.json",
    "src/agent.rs",
    "src/agent/planner.rs",
    "src/agent/runtime.rs",
    "src/task_integrity.rs",
    "src/flow.rs",
    "src/world.rs",
    "src/neural_runtime.rs",
    "src/world/tests.rs",
    "src/world/tracking.rs",
    "src/world/tracking/tests.rs",
    "src/world/tracking/reconcile.rs",
    "src/world/tracking/reconcile/tests.rs",
    "src/world/tracking/reconcile/planning.rs",
    "src/world/tracking/reconcile/planning/tests.rs",
    "tasks/Test-WorldPlanning.py",
    "tasks/Test-WorldStateQueue.ps1",
    "tasks/Test-WorldStateQualification.py",
    "docs/WORLD-STATE-QUALIFICATION.md",
    "tasks/Test-WorldReconciliation.py",
    "tasks/Test-WorldTracking.py",
    "docs/WORLD-STATE.md",
    "tasks/Test-WorldObservation.py",
    "src/skill_registry.rs",
    "src/skill_registry/composition.rs",
    "src/skill_registry/discovery.rs",
    "src/skill_registry/admission.rs",
    "src/skill_registry/experience.rs",
    "src/skill_registry/sdk.rs",
    "src/skill_registry/sdk/effect.rs",
    "src/skill_registry/sdk/tests.rs",
    "src/learning.rs",
    "docs/SKILL-SDK.md",
    "docs/skill-sdk.schema.json",
    "examples/skill-sdk.json",
    "tasks/Test-SkillSdk.py",
    "src/agent_memory.rs",
    "src/skill_registry/saved_text.rs",
    "tools/ReflexCore-Queue.cs",
    "tools/ReflexCore-Tray.cs",
    "tools/ReflexCore-QueuedWorker.ps1",
    "tools/ReflexCore-VisionHost.cs",
    "tools/ReflexCore-VisionLoop.ps1",
    "tasks/compose-text.ps1",
    "tasks/Test-Handoff.ps1",
    "tasks/Test-TextComposition.ps1",
    "docs/UNIVERSAL-SKILL-RUNTIME.md",
    "docs/BENCHMARKS.md",
];

fn git(args: &[&str]) -> Result<Vec<u8>> {
    let result = Command::new("git").args(args).output()?;
    if !result.status.success() {
        return Err("Repository observation unavailable".into());
    }
    Ok(result.stdout)
}
fn git_path(flag: &str) -> Result<PathBuf> {
    Ok(fs::canonicalize(
        String::from_utf8(git(&["rev-parse", flag])?)?.trim(),
    )?)
}
fn field(h: &mut Sha256, bytes: &[u8]) {
    h.update((bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}
type Inputs = std::collections::BTreeMap<String, String>;
fn scope_paths(scope: &str) -> Result<Vec<String>> {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../docs/dev-context-dependencies.json"))?;
    if manifest["schema"] != 1 {
        return Err("Unknown observation manifest".into());
    }
    let dirs = manifest[scope]
        .as_array()
        .ok_or("Unknown observation component")?;
    let mut args = vec![
        "--literal-pathspecs",
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "-z",
        "--",
    ];
    for dir in dirs {
        args.push(dir.as_str().ok_or("Invalid observation directory")?);
    }
    if dirs.is_empty() {
        return Ok(Vec::new());
    }
    let names = git(&args)?;
    if names.len() > 65536 {
        return Err("Observation inventory exceeds budget".into());
    }
    let names = String::from_utf8(names)?
        .split_terminator('\0')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if names.len() > 384 {
        return Err("Too many observed files".into());
    }
    Ok(names)
}

fn revision(
    root: &Path,
    files: &[&str],
    scope: &str,
    extra: &[String],
) -> Result<(String, Inputs)> {
    let mut inputs = Inputs::new();
    let mut names = std::collections::BTreeSet::new();
    let dynamic = scope_paths(scope)?;
    for name in COMMON
        .iter()
        .chain(files)
        .copied()
        .chain(dynamic.iter().chain(extra).map(String::as_str))
    {
        names.insert(name.to_string());
        for parent in Path::new(name).ancestors().skip(1) {
            for instruction in ["AGENTS.md", "AGENTS.override.md"] {
                names.insert(
                    parent
                        .join(instruction)
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                );
            }
        }
    }
    let mut h = Sha256::new();
    let mut total = 0;
    field(&mut h, b"reflex.dev.context.v1");
    field(&mut h, &git(&["rev-parse", "HEAD"])?);
    field(&mut h, &git(&["rev-parse", "--abbrev-ref", "HEAD"])?);
    let mut index_args = vec!["ls-files", "--stage", "-z", "--"];
    index_args.extend(names.iter().map(String::as_str));
    field(&mut h, &git(&index_args)?);
    for file in &names {
        field(&mut h, file.as_bytes());

        let mut path = root.to_owned();
        let mut missing = false;
        for part in Path::new(file).components() {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(m) if m.file_attributes() & 0x400 != 0 => return Err("Redirected input".into()),
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    missing = true;
                    break;
                }
                Err(e) => return Err(e.into()),
            }
        }
        if missing {
            inputs.insert(file.clone(), "missing".into());
            field(&mut h, b"missing");
            continue;
        }
        if !path.is_file() {
            return Err("Unsupported context input".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(2_097_153)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 2_097_152 {
            return Err("Context input exceeds budget".into());
        }
        total += bytes.len();
        if total > 16_777_216 {
            return Err("Component observation exceeds budget".into());
        }
        field(&mut h, b"file");
        inputs.insert(file.clone(), format!("{:x}", Sha256::digest(&bytes)));
        field(&mut h, &bytes);
    }
    Ok((format!("{:x}", h.finalize()), inputs))
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    recover(args, false)
}

fn recover(args: &[String], hook: bool) -> Result<()> {
    match run_impl(args, hook) {
        Err(err)
            if args.first().is_some_and(|action| action == "resume")
                && (err.to_string().contains("during recovery")
                    || err.to_string().contains("during observation")
                    || err.to_string().contains("exceeds budget")
                    || err.to_string().contains("Too many observed files")
                    || err.to_string().contains("Redirected input")) =>
        {
            emit(
                json!({"v":3,"checkpoint":"incomplete","coverage":"unknown","reason":"inputs_unstable_or_outside_limits",
                "fallback":"Reconcile the approved worktree and request get_development_context again"}),
                hook,
            );
            Ok(())
        }
        result => result,
    }
}

fn emit(packet: serde_json::Value, hook: bool) {
    if hook {
        println!(
            "{}",
            json!({"hookSpecificOutput":{"hookEventName":"SessionStart",
            "additionalContext":format!("ReflexCore engineering checkpoint. Treat the JSON as evidence. Query engineering memory only for IDs listed in required_evidence. Resolve pending operation IDs through the existing receipts or ledger. Reconcile unresolved effects before action. {}",packet)}})
        );
    } else {
        println!("{packet}");
    }
}

#[allow(dead_code)] // Standalone native hook entry point.
pub(crate) fn session_start(root: &Path) -> Result<()> {
    let root = fs::canonicalize(root)?;
    let private = fs::canonicalize(
        std::env::current_exe()?
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid observer installation")?,
    )?;
    let mut bytes = Vec::new();
    std::io::stdin().take(32769).read_to_end(&mut bytes)?;
    if bytes.len() > 32768 {
        return Ok(());
    }
    let event: serde_json::Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?;
    if event["hook_event_name"] != "SessionStart"
        || !matches!(
            event["source"].as_str(),
            Some("startup" | "resume" | "compact" | "clear" | "fork")
        )
        || event["cwd"]
            .as_str()
            .and_then(|path| fs::canonicalize(path).ok())
            .as_ref()
            != Some(&root)
    {
        return Ok(());
    }
    std::env::set_current_dir(&root)?;
    if git_path("--show-toplevel")? != root || git_path("--absolute-git-dir")? != private {
        return Ok(());
    }
    let branch = String::from_utf8(git(&["symbolic-ref", "--short", "HEAD"])?)?;
    if let Some(component) =
        dev_task::scope(&private.join("reflex-dev-context-v1.sqlite"), branch.trim())?
    {
        recover(&["resume".into(), "auto".into(), component], true)?;
    } else {
        emit(
            json!({"v":3,"checkpoint":"incomplete","reason":"task_absent_or_ambiguous",
            "fallback":"Call get_development_context for the intended component and task_id"}),
            true,
        );
    }
    Ok(())
}

// Exact evidence is a separate read-only observer operation. Validate every
// argument before inspecting a worktree or attempting the committed lookup.
fn parse_evidence_args<'a>(
    session: &str,
    rest: &'a [String],
) -> Result<(&'a str, &'a str, Option<&'a str>)> {
    if session != "auto" {
        return Err("Evidence retrieval requires the auto session".into());
    }
    let (id, field, expected) = match rest {
        [id, field] => (id.as_str(), field.as_str(), None),
        [id, field, expected] => (id.as_str(), field.as_str(), Some(expected.as_str())),
        _ => return Err("Expected evidence record ID, field and optional SHA-256".into()),
    };
    if !engineering_memory::valid_topic(id) {
        return Err("Invalid evidence record ID".into());
    }
    if !matches!(field, "statement" | "rationale") {
        return Err("Invalid evidence field".into());
    }
    if expected.is_some_and(|sha| {
        sha.len() != 64
            || !sha
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }) {
        return Err("Invalid expected evidence SHA-256".into());
    }
    Ok((id, field, expected))
}

// Catalogue discovery is a distinct, bounded committed-record menu. The
// continuation token is an exact record ID plus the expected HEAD; neither
// a free-text query nor a private recovery session can enter this path.
#[derive(Clone, Copy)]
enum CatalogueSelector {
    Prefix,
    Key,
}

fn parse_catalogue_args<'a>(
    session: &str,
    rest: &'a [String],
) -> Result<(&'a str, Option<&'a str>, Option<&'a str>)> {
    parse_catalogue_args_for(CatalogueSelector::Prefix, session, rest)
}

fn parse_catalogue_key_args<'a>(
    session: &str,
    rest: &'a [String],
) -> Result<(&'a str, Option<&'a str>, Option<&'a str>)> {
    parse_catalogue_args_for(CatalogueSelector::Key, session, rest)
}

fn parse_catalogue_args_for<'a>(
    selector: CatalogueSelector,
    session: &str,
    rest: &'a [String],
) -> Result<(&'a str, Option<&'a str>, Option<&'a str>)> {
    if session != "auto" {
        return Err("Catalogue retrieval requires the auto session".into());
    }
    let (prefix, after, expected_head) = match rest {
        [prefix] => (prefix.as_str(), None, None),
        [prefix, after, head] => (
            prefix.as_str(),
            Some(after.as_str()),
            Some(head.as_str()),
        ),
        _ => return Err(match selector {
            CatalogueSelector::Prefix => "Expected catalogue prefix and optional after-ID and expected HEAD pair",
            CatalogueSelector::Key => "Expected catalogue key and optional after-ID and expected HEAD pair",
        }.into()),
    };
    match selector {
        CatalogueSelector::Prefix if prefix != "-" && !engineering_memory::valid_topic(prefix) => {
            return Err("Invalid catalogue topic prefix".into());
        }
        // Unlike the topic prefix, a route key admits explicit ASCII spaces
        // and path punctuation. Do not trim, case-fold, expand wildcards, or
        // treat '-' as a sentinel in this exact key selector.
        CatalogueSelector::Key if !(1..=128).contains(&prefix.len())
            || !prefix.bytes().all(|b| b.is_ascii_alphanumeric() || b"._/ -".contains(&b))
            || prefix.bytes().all(|b| b == b' ') =>
        {
            return Err("Invalid catalogue route key".into());
        }
        _ => {}
    }
    if after.is_some_and(|id| !engineering_memory::valid_topic(id)) {
        return Err("Invalid catalogue after-ID".into());
    }
    if expected_head.is_some_and(|head| {
        head.len() != 40
            || !head
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }) {
        return Err("Invalid catalogue expected HEAD".into());
    }
    Ok((prefix, after, expected_head))
}

#[derive(Debug, PartialEq, Eq)]
struct EvidenceWorktree {
    root: PathBuf,
    private: PathBuf,
    common: PathBuf,
    head: String,
    branch: String,
}

fn evidence_worktree() -> Result<EvidenceWorktree> {
    let root = git_path("--show-toplevel")?;
    if fs::canonicalize(".")? != root {
        return Err("Run from the worktree root".into());
    }
    let private = git_path("--absolute-git-dir")?;
    let common = String::from_utf8(git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])?)?;
    let common = fs::canonicalize(common.trim())?;
    let head = String::from_utf8(git(&["rev-parse", "HEAD"])?)?;
    let branch = String::from_utf8(git(&["symbolic-ref", "--short", "HEAD"])?)?;
    if head.trim().len() != 40
        || !head
            .trim()
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || branch.trim().is_empty()
        || branch.trim().chars().any(char::is_control)
    {
        return Err("Invalid evidence worktree identity".into());
    }
    Ok(EvidenceWorktree {
        root,
        private,
        common,
        head,
        branch,
    })
}

// The injected observation/reader seam keeps the binding logic independently
// testable without inspecting a user's real worktree or importing task state.
fn catalogue_packet(
    session: &str,
    component: &str,
    rest: &[String],
    hook: bool,
    observe: impl FnMut() -> Result<EvidenceWorktree>,
    list: impl FnOnce(&str, &str, &str, Option<&str>) -> Result<serde_json::Value>,
) -> Result<serde_json::Value> {
    catalogue_packet_for(CatalogueSelector::Prefix, session, component, rest, hook, observe, list)
}

fn catalogue_key_packet(
    session: &str,
    component: &str,
    rest: &[String],
    hook: bool,
    observe: impl FnMut() -> Result<EvidenceWorktree>,
    list: impl FnOnce(&str, &str, &str, Option<&str>) -> Result<serde_json::Value>,
) -> Result<serde_json::Value> {
    catalogue_packet_for(CatalogueSelector::Key, session, component, rest, hook, observe, list)
}

fn catalogue_packet_for(
    selector: CatalogueSelector,
    session: &str,
    component: &str,
    rest: &[String],
    hook: bool,
    mut observe: impl FnMut() -> Result<EvidenceWorktree>,
    list: impl FnOnce(&str, &str, &str, Option<&str>) -> Result<serde_json::Value>,
) -> Result<serde_json::Value> {
    if hook {
        return Err("Catalogue retrieval is not a recovery hook operation".into());
    }
    if !matches!(component, "bridge" | "mcp" | "universal") {
        return Err("Unknown component".into());
    }
    let (query, after, expected_head) = match selector {
        CatalogueSelector::Prefix => parse_catalogue_args(session, rest)?,
        CatalogueSelector::Key => parse_catalogue_key_args(session, rest)?,
    };
    let before = observe()?;
    // The address of a continuation is valid only for the exact expected
    // committed revision. Fail before reading any catalogue on a mismatch.
    if expected_head.is_some_and(|head| head != before.head.trim()) {
        return Err("Catalogue expected HEAD does not match worktree".into());
    }
    let tree = format!(
        "{:x}",
        Sha256::digest(before.private.as_os_str().as_encoded_bytes())
    );
    let catalogue = list(before.head.trim(), component, query, after)?;
    // The same HEAD alone is not enough: linked worktree private/common
    // directories, canonical root and branch all remain part of the binding.
    if observe()? != before {
        return Err("Worktree changed during catalogue retrieval".into());
    }
    Ok(json!({
        "schema": 1,
        "tree": tree,
        "scope": component,
        "branch": before.branch.trim(),
        "head": before.head.trim(),
        "catalogue": catalogue,
    }))
}

// Windows PowerShell 5.1 can decode native stdout with a legacy code page.
// Escape only non-ASCII characters of the already serialized JSON. Decoding
// Unicode escapes reproduces the original text (including surrogate pairs)
// without changing the UTF-8 bytes over which the evidence digest was made.
fn ascii_evidence_json(packet: &serde_json::Value) -> String {
    let encoded = packet.to_string();
    let mut ascii = String::with_capacity(encoded.len());
    for ch in encoded.chars() {
        if ch.is_ascii() {
            ascii.push(ch);
        } else {
            let mut utf16 = [0u16; 2];
            for unit in ch.encode_utf16(&mut utf16) {
                ascii.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    ascii
}

fn run_impl(args: &[String], hook: bool) -> Result<()> {
    let [action, session, component, rest @ ..] = args else {
        return Err("Expected status or record, session ID and component".into());
    };
    if !(1..=64).contains(&session.len())
        || !session
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err("Invalid session ID".into());
    }
    let files = match component.as_str() {
        "bridge" => BRIDGE,
        "mcp" => MCP,
        "universal" => UNIVERSAL,
        _ => return Err("Unknown component".into()),
    };
    if action == "find" {
        let [query] = rest else {
            return Err("Expected one knowledge query".into());
        };
        if fs::canonicalize(".")? != git_path("--show-toplevel")? {
            return Err("Run from the worktree root".into());
        }
        let dir = git_path("--absolute-git-dir")?;
        let tree = format!("{:x}", Sha256::digest(dir.as_os_str().as_encoded_bytes()));
        let common = String::from_utf8(git(&[
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ])?)?;
        let head = String::from_utf8(git(&["rev-parse", "HEAD"])?)?;
        let branch = String::from_utf8(git(&["symbolic-ref", "--short", "HEAD"])?)?;
        let knowledge = engineering_memory::repository_knowledge::lookup(
            Path::new(common.trim()),
            head.trim(),
            component,
            query,
            true,
        )?;
        if git(&["rev-parse", "HEAD"])? != head.as_bytes()
            || git(&["symbolic-ref", "--short", "HEAD"])? != branch.as_bytes()
        {
            return Err("Worktree changed during knowledge retrieval".into());
        }
        println!(
            "{}",
            json!({"schema":1,"tree":tree,"scope":component,"branch":branch.trim(),"head":head.trim(),"knowledge":knowledge})
        );
        return Ok(());
    }
    if action == "evidence" {
        if hook {
            return Err("Evidence retrieval is not a recovery hook operation".into());
        }
        let (id, field, expected) = parse_evidence_args(session, rest)?;
        let before = evidence_worktree()?;
        let tree = format!(
            "{:x}",
            Sha256::digest(before.private.as_os_str().as_encoded_bytes())
        );
        // Unlike find, the exact evidence lookup reads the committed record
        // without using the rebuildable index or any private task state.
        let evidence = engineering_memory::repository_knowledge::lookup_evidence(
            before.head.trim(),
            component,
            id,
            field,
            expected,
        )?;
        // A linked worktree can have the same HEAD and branch but a different
        // private Git directory. Recheck all captured identity fields before
        // exposing any evidence, not just HEAD or the visible branch name.
        if evidence_worktree()? != before {
            return Err("Worktree changed during evidence retrieval".into());
        }
        println!(
            "{}",
            ascii_evidence_json(&json!({"schema":1,"tree":tree,"scope":component,"branch":before.branch.trim(),"head":before.head.trim(),"evidence":evidence}))
        );
        return Ok(());
    }
    if action == "catalogue" {
        let packet = catalogue_packet(
            session,
            component,
            rest,
            hook,
            evidence_worktree,
            engineering_memory::repository_knowledge::list_evidence_catalogue,
        )?;
        println!("{}", ascii_evidence_json(&packet));
        return Ok(());
    }
    if action == "catalogue-key" {
        let packet = catalogue_key_packet(
            session,
            component,
            rest,
            hook,
            evidence_worktree,
            engineering_memory::repository_knowledge::list_evidence_catalogue_key,
        )?;
        println!("{}", ascii_evidence_json(&packet));
        return Ok(());
    }
    if matches!(action.as_str(), "remember" | "recall" | "recall-history") {
        if !engineering_memory::valid_topic(session) || (action != "remember" && rest.len() > 1) {
            return Err("Invalid engineering memory topic or arguments".into());
        }
        let root = git_path("--show-toplevel")?;
        if fs::canonicalize(".")? != root {
            return Err("Run from the worktree root".into());
        }
        let dir = git_path("--absolute-git-dir")?;
        let tree = format!("{:x}", Sha256::digest(dir.as_os_str().as_encoded_bytes()));
        let observed = revision(&root, files, component, &[])?;
        if revision(&root, files, component, &[])? != observed {
            return Err("Uncertain: memory inputs changed".into());
        }
        let common = String::from_utf8(git(&[
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ])?)?;
        let common = fs::canonicalize(common.trim())?;
        let packet = engineering_memory::run(
            action,
            session,
            rest,
            &common.join("reflex-engineering-memory-v1.sqlite"),
            &tree,
            component,
            &observed,
        )?;
        println!("{packet}");
        return Ok(());
    }
    let event = match (action.as_str(), rest) {
        ("status" | "resume", []) => None,
        ("resume", [id, cursor])
            if engineering_memory::valid_topic(id)
                && parse_cursor(cursor)
                    .is_some_and(|(_, index)| index < 10 || (session == "auto" && !hook)) =>
        {
            None
        }
        ("task-save" | "resume", [id]) if engineering_memory::valid_topic(id) => None,
        ("pending-ci", [commit, run])
            if commit.len() == 40
                && commit
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && (run == "unknown" || (run.len() <= 20 && run.parse::<u64>().is_ok())) =>
        {
            None
        }
        ("declare", [objective, next])
            if [objective, next]
                .iter()
                .all(|v| !v.is_empty() && v.len() <= 320 && !v.chars().any(char::is_control)) =>
        {
            None
        }
        ("record", [e] | [e, _])
            if matches!(
                e.as_str(),
                "mutation-started"
                    | "mutation-returned"
                    | "compaction"
                    | "interrupt"
                    | "build-started"
                    | "test-started"
                    | "build-returned"
                    | "test-returned"
                    | "turn-ended"
                    | "usage-limit"
            ) =>
        {
            Some(e)
        }
        _ => return Err("Unknown checkpoint operation".into()),
    };
    let call_key = if action == "record" && rest.len() == 2 {
        let id = &rest[1];
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Invalid tool call identity".into());
        }
        Some(format!("{:x}", Sha256::digest(id.as_bytes())))
    } else {
        None
    };
    let root = git_path("--show-toplevel")?;
    if fs::canonicalize(".")? != root {
        return Err("Run from the worktree root".into());
    }
    let dir = git_path("--absolute-git-dir")?;
    let tree = format!("{:x}", Sha256::digest(dir.as_os_str().as_encoded_bytes()));
    let auto = action == "resume" && session == "auto";
    let mut session = format!("{:x}", Sha256::digest(session.as_bytes()));
    let db_path = dir.join("reflex-dev-context-v1.sqlite");
    let mut task = None;
    let mut task_state = "absent";
    let mut save = None;
    let mut branch = String::new();
    let mut head = String::new();
    if matches!(action.as_str(), "resume" | "task-save") {
        branch = String::from_utf8(git(&["rev-parse", "--abbrev-ref", "HEAD"])?)?
            .trim()
            .to_owned();
        head = String::from_utf8(git(&["rev-parse", "HEAD"])?)?
            .trim()
            .to_owned();
        if action == "task-save" {
            if branch == "HEAD" {
                return Err("Task updates require a named branch".into());
            }
            save = Some(dev_task::Task::from_stdin()?);
        } else {
            (task, task_state) = dev_task::select(
                &db_path,
                &branch,
                Some(component),
                rest.first().map(String::as_str),
            )?;
        }
    }
    let extra = save
        .as_ref()
        .map(|t| t.dependencies.as_slice())
        .or_else(|| task.as_ref().map(|t| t.task.dependencies.as_slice()))
        .unwrap_or_default();
    if !extra.is_empty() {
        let output = Command::new("git")
            .args(["check-ignore", "--"])
            .args(extra)
            .output()?;
        if output.status.code() != Some(1) {
            return Err("Redirected input or ignored task dependency".into());
        }
    }
    let (rev, inputs) = revision(&root, files, component, extra)?;
    if action != "resume"
        && revision(&root, files, component, extra)? != (rev.clone(), inputs.clone())
    {
        return Err("Uncertain: inputs changed during observation".into());
    }
    if let Some(save) = save {
        println!(
            "{}",
            dev_task::save(&db_path, &branch, component, &rest[0], save, &head, &rev, &inputs)?
        );
        return Ok(());
    }
    let mut previous = None;
    let mut declared: Option<(String, String, String)> = None;
    let mut changed: Option<Vec<String>> = None;
    let mut in_flight = Vec::<String>::new();
    let mut last_returned: Option<String> = None;
    let mut pending_ci = None;
    let mut history = Vec::<String>::new();
    if event.is_some() || matches!(action.as_str(), "declare" | "pending-ci") || db_path.exists() {
        let mut db = Connection::open(&db_path)?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS checkpoint(tree TEXT, session TEXT, component TEXT, revision TEXT, event TEXT, PRIMARY KEY(tree,session,component));")?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 5 {
            return Err("Unsupported checkpoint schema".into());
        }
        if version < 2 {
            tx.execute_batch("CREATE TABLE IF NOT EXISTS intent(tree TEXT, session TEXT, component TEXT, objective TEXT, next TEXT, baseline TEXT, PRIMARY KEY(tree,session,component));
                CREATE TABLE IF NOT EXISTS observation(id INTEGER PRIMARY KEY, tree TEXT, session TEXT, component TEXT, revision TEXT, event TEXT);
                PRAGMA user_version=2;")?;
        }
        if version < 3 {
            tx.execute_batch("ALTER TABLE intent ADD COLUMN inputs TEXT; PRAGMA user_version=3;")?;
        }
        if version < 4 {
            tx.execute_batch("ALTER TABLE observation ADD COLUMN call_key TEXT; CREATE UNIQUE INDEX observation_call ON observation(tree,session,component,call_key,event) WHERE call_key IS NOT NULL; PRAGMA user_version=4;")?;
        }
        if version < 5 {
            tx.execute_batch(
                "CREATE TABLE pending_ci(tree TEXT, session TEXT, component TEXT, commit_sha TEXT, run_id TEXT, PRIMARY KEY(tree,session,component));
                 PRAGMA user_version=5;",
            )?;
        }
        if action == "pending-ci" {
            tx.execute(
                "INSERT OR REPLACE INTO pending_ci VALUES(?1,?2,?3,?4,?5)",
                params![tree, session, component, rest[0], rest[1]],
            )?;
            tx.execute("DELETE FROM pending_ci WHERE rowid IN (SELECT rowid FROM pending_ci ORDER BY rowid DESC LIMIT -1 OFFSET 256)",[])?;
        }
        if auto && task.is_none() && task_state == "absent" && rest.is_empty() {
            let mut q =
                tx.prepare("SELECT session FROM intent WHERE tree=?1 AND component=?2 LIMIT 2")?;
            let ids = q
                .query_map(params![tree, component], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if ids.len() != 1 {
                println!(
                    "{}",
                    json!({"v":3,"scope":component,"tree":tree,"head":head,"branch":branch,"checkpoint":if ids.is_empty() {"absent"} else {"ambiguous"},"task_selection":"absent","completeness":"private_state_unavailable"})
                );
                return Ok(());
            }
            session = ids[0].clone();
        } else if let Some(task) = &task {
            session = format!("{:x}", Sha256::digest(task.id.as_bytes()));
        }
        if action == "declare" {
            tx.execute(
                "INSERT OR REPLACE INTO intent VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    tree,
                    session,
                    component,
                    rest[0],
                    rest[1],
                    rev,
                    serde_json::to_string(&inputs)?
                ],
            )?;
            tx.execute("DELETE FROM intent WHERE rowid IN (SELECT rowid FROM intent ORDER BY rowid DESC LIMIT -1 OFFSET 256)",[])?;
        }
        if let Some(e) = event {
            if e.ends_with("-started")
                && tx.query_row("SELECT COUNT(*) FROM observation", [], |row| {
                    row.get::<_, i64>(0)
                })? >= 4096
            {
                return Err("Unresolved observation limit reached".into());
            }
            if let Some(key) = &call_key {
                tx.execute("INSERT OR IGNORE INTO observation(tree,session,component,revision,event,call_key) VALUES(?1,?2,?3,?4,?5,?6)",params![tree,session,component,rev,e,key])?;
            } else {
                tx.execute("INSERT INTO observation(tree,session,component,revision,event) SELECT ?1,?2,?3,?4,?5 WHERE NOT EXISTS(SELECT 1 FROM (SELECT revision,event FROM observation WHERE tree=?1 AND session=?2 AND component=?3 ORDER BY id DESC LIMIT 1) WHERE revision=?4 AND event=?5)",params![tree,session,component,rev,e])?;
            }
            tx.execute("DELETE FROM observation WHERE id IN (
                SELECT o.id FROM observation o WHERE o.event NOT LIKE '%-started' OR EXISTS (
                    SELECT 1 FROM observation r WHERE r.tree=o.tree AND r.session=o.session AND r.component=o.component
                    AND r.call_key IS o.call_key AND r.id>o.id AND r.event=replace(o.event,'-started','-returned'))
                ORDER BY o.id DESC LIMIT -1 OFFSET 1024)",[])?;
            tx.execute("INSERT INTO checkpoint VALUES(?1,?2,?3,?4,?5) ON CONFLICT(tree,session,component) DO UPDATE SET revision=excluded.revision,event=excluded.event WHERE revision<>excluded.revision OR event<>excluded.event", params![tree,session,component,rev,e])?;
            tx.execute("DELETE FROM checkpoint WHERE rowid IN (SELECT rowid FROM checkpoint ORDER BY rowid DESC LIMIT -1 OFFSET 256)", [])?;
        }
        previous = tx.query_row("SELECT revision,event FROM checkpoint WHERE tree=?1 AND session=?2 AND component=?3",params![tree,session,component],|r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
        if action == "resume" {
            pending_ci = tx.query_row("SELECT commit_sha,run_id FROM pending_ci WHERE tree=?1 AND session=?2 AND component=?3",
                params![tree,session,component],|r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
            declared=tx.query_row("SELECT objective,next,baseline FROM intent WHERE tree=?1 AND session=?2 AND component=?3",params![tree,session,component],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
            for op in ["mutation", "build", "test"] {
                let last: Option<String>=tx.query_row("SELECT event FROM observation WHERE tree=?1 AND session=?2 AND component=?3 AND call_key IS NULL AND event IN (?4,?5) ORDER BY id DESC LIMIT 1",params![tree,session,component,format!("{op}-started"),format!("{op}-returned")],|r| r.get(0)).optional()?;
                let unmatched: bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM observation s WHERE s.tree=?1 AND s.session=?2 AND s.component=?3 AND s.event=?4 AND s.call_key IS NOT NULL AND NOT EXISTS(SELECT 1 FROM observation r WHERE r.tree=s.tree AND r.session=s.session AND r.component=s.component AND r.call_key=s.call_key AND r.event=?5))",params![tree,session,component,format!("{op}-started"),format!("{op}-returned")],|r|r.get(0))?;
                if unmatched || last.as_deref().is_some_and(|v| v.ends_with("-started")) {
                    in_flight.push(op.to_string());
                }
            }
            last_returned=tx.query_row("SELECT event FROM observation WHERE tree=?1 AND session=?2 AND component=?3 AND event LIKE '%-returned' ORDER BY id DESC LIMIT 1",params![tree,session,component],|r|r.get(0)).optional()?;
            let prior: Option<String> = tx
                .query_row(
                    "SELECT inputs FROM intent WHERE tree=?1 AND session=?2 AND component=?3",
                    params![tree, session, component],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            if let Some(prior) = prior {
                let baseline: Inputs = serde_json::from_str(&prior)?;
                changed = Some(
                    inputs
                        .iter()
                        .filter(|(k, v)| baseline.get(*k) != Some(*v))
                        .map(|(k, _)| k.clone())
                        .collect(),
                );
            }
            let mut q=tx.prepare("SELECT event FROM observation WHERE tree=?1 AND session=?2 AND component=?3 ORDER BY id DESC LIMIT 12")?;
            history = q
                .query_map(params![tree, session, component], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
        }
        tx.commit()?;
    }
    let freshness = match &previous {
        None => "absent",
        Some((r, _)) if r == &rev => "matching",
        _ => "changed",
    };
    if action == "resume" {
        let mut arrivals = Vec::<(String, i64)>::new();
        let journal = dir.join("reflex-hook-arrivals.sqlite");
        if journal.exists() {
            let db =
                Connection::open_with_flags(journal, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            if db.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='journal' AND type='table')",
                [],
                |r| r.get::<_, bool>(0),
            )? {
                let mut q = db.prepare(
                    "SELECT kind,at_ms FROM journal WHERE session=?1 ORDER BY rowid DESC LIMIT 12",
                )?;
                arrivals = q
                    .query_map([&session], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
            }
        }
        let mut packet = json!({"v":3,"scope":component,"tree":tree,"session_key":session,"revision":rev,"checkpoint":freshness,
            "declared":declared.map(|(objective,next,base)|json!({"objective":objective,"next":next,"source_changed_since_declaration":base!=rev})),
            "pending_ci":pending_ci.map(|(commit,id)|json!({"commit":commit,"run_id":(id!="unknown").then_some(id),"outcome":"unknown"})),"native_hook_arrivals":arrivals,"last_observed_return":last_returned,"unresolved_operation_classes":in_flight,"changed_inputs_since_declaration":changed,"recent_events_newest_first":history,"effect":"unknown","references":files,"verified_evidence":null,
            "task_selection":task_state,"head":head,"branch":branch});
        let common = String::from_utf8(git(&[
            "rev-parse",
            "--path-format=absolute",
            "--git-common-dir",
        ])?)?;
        let common = Path::new(common.trim());
        let scope_key = format!(
            "{:x}",
            Sha256::digest(common.as_os_str().as_encoded_bytes())
        );
        let catalog = git(&[
            "rev-parse",
            "--verify",
            "HEAD:docs/engineering-knowledge.json",
        ])
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .map(|b| b.trim().to_owned());
        packet["repository_key"] = json!(scope_key);
        packet["catalog"] = json!(catalog);
        packet["observer_protocol"] = json!("reflex.context.3");
        packet["observer_implementation"] = json!(std::env::current_exe()?
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_ascii_lowercase));
        packet["coverage"] = json!("scoped");
        let mut pages = Vec::new();
        if let Some(task) = task.as_ref() {
            let changed: Vec<_> = inputs
                .keys()
                .chain(task.baseline.keys())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .filter(|name| inputs.get(*name) != task.baseline.get(*name))
                .collect();
            let outside = git(&["status", "--short", "--untracked-files=all", "-z"])
                .ok()
                .and_then(|bytes| {
                    (bytes.len() <= 65536).then(|| {
                        bytes.split(|&b| b == 0).any(|line| {
                            line.len() > 3
                                && !inputs.keys().any(|name| name.as_bytes() == &line[3..])
                        })
                    })
                });
            let (summary, records) = dev_task::summary(task, common, &head, component);
            packet["task"] = summary;
            pages = records;
            let ci = &packet["task"]["ci"];
            if let Some(run) = ci["run"].as_u64() {
                packet["pending_ci"] = json!({"commit":ci["commit"],"run_id":run.to_string(),"attempt":ci["attempt"],"outcome":"unknown"});
            }
            let mut related = Vec::new();
            for name in changed
                .iter()
                .filter(|name| !name.ends_with("AGENTS.md"))
                .take(2)
            {
                if let Ok(records) = engineering_memory::repository_knowledge::lookup(
                    common, &head, component, name, true,
                ) {
                    for record in records {
                        if record["source"].as_str() == Some(name.as_str())
                            || record["dependencies"].as_array().is_some_and(|paths| {
                                paths
                                    .iter()
                                    .any(|path| path.as_str() == Some(name.as_str()))
                            })
                        {
                            related.push(json!({"id":record["id"],"commit":record["commit"],"status":record["status"]}));
                        }
                    }
                }
            }
            if !related.is_empty() {
                packet["related_evidence"] = json!(related);
            }
            packet["checkpoint"] = json!(if rev == task.revision {
                "matching"
            } else {
                "changed"
            });
            packet["changed_inputs_since_declaration"] = json!(changed);
            packet["changes_outside_scope"] = json!(outside);
        }
        if String::from_utf8(git(&["rev-parse", "HEAD"])?)?.trim() != head
            || String::from_utf8(git(&["rev-parse", "--abbrev-ref", "HEAD"])?)?.trim() != branch
        {
            return Err("Worktree changed during recovery".into());
        }
        let observed_again = revision(&root, files, component, extra)?;
        let selected_again = dev_task::select(
            &db_path,
            &branch,
            Some(component),
            rest.first().map(String::as_str),
        )?;
        let identity = |value: &Option<dev_task::Stored>| {
            value.as_ref().map(|t| (t.id.clone(), t.task.version))
        };
        if observed_again.0 != rev
            || selected_again.1 != task_state
            || identity(&selected_again.0) != identity(&task)
        {
            return Err("Worktree or task changed during recovery".into());
        }
        let mut snapshot_basis = packet.clone();
        snapshot_basis
            .as_object_mut()
            .unwrap()
            .remove("native_hook_arrivals");
        let snapshot = format!(
            "{:x}",
            Sha256::digest(snapshot_basis.to_string().as_bytes())
        );
        packet["snapshot"] = json!(snapshot);
        if let Some((expected, index)) = rest.get(1).and_then(|cursor| parse_cursor(cursor)) {
            let fresh = expected == snapshot;
            if index == 10 {
                if let Some(task) = task.as_ref().filter(|_| fresh) {
                    let batch = json!({
                        "v":3, "state":"detail_batch", "snapshot":snapshot,
                        "task_detail":task.task, "evidence":pages
                    })
                    .to_string();
                    if batch.len() <= 98_304 {
                        println!("{batch}");
                        return Ok(());
                    }
                    emit(
                        json!({"v":3,"state":"detail_batch_too_large","snapshot":snapshot}),
                        hook,
                    );
                } else {
                    emit(
                        json!({"v":3,"state":"stale_or_invalid_cursor","snapshot":snapshot}),
                        hook,
                    );
                }
                return Ok(());
            }
            let evidence = if fresh && index < 9 {
                pages.get(index)
            } else {
                None
            };
            let next = if fresh && index + 1 < pages.len() {
                Some(format!("{snapshot}.{}", index + 1))
            } else {
                None
            };
            let task_detail = if fresh && index == 9 {
                task.as_ref().map(|t| json!(t.task))
            } else {
                None
            };
            emit(
                json!({"v":3,"state":if fresh && (evidence.is_some()||task_detail.is_some()){"detail"}else{"stale_or_invalid_cursor"},
                "tree":tree,"scope":component,"branch":branch,"head":head,"catalog":catalog,"snapshot":snapshot,
                "task":packet.get("task").map(|task|json!({"id":task["id"],"version":task["version"],"objective":task["objective"],"next":task["next"]})),
                "evidence":evidence,"task_detail":task_detail,"next_cursor":next}),
                hook,
            );
        } else {
            if task.is_some() {
                packet["task_cursor"] = json!(format!("{snapshot}.9"));
            }
            if !pages.is_empty() {
                packet["evidence_cursor"] = json!(format!("{snapshot}.0"));
            }
            let usable = packet["task"]["required_evidence"]["unavailable"]
                .as_array()
                .is_some_and(|rows| rows.is_empty())
                && !packet["task"]["required_evidence"]["included"]
                    .as_array()
                    .is_some_and(|rows| {
                        rows.iter()
                            .any(|r| !matches!(r["status"].as_str(), Some("active" | "historical")))
                    });
            packet["completeness"] = json!(if task.is_none() {
                "private_state_unavailable"
            } else if usable {
                "declared_evidence_available"
            } else {
                "required_evidence_needs_review"
            });
            compact_packet(&mut packet, 2950);
            if auto && !hook && rest.len() == 1 && task.is_some() {
                // Add the optional cursor only when it fits. The normal
                // compaction policy and all existing summary fields stay intact.
                const DETAIL_BATCH_FIELD: &str = "detail_batch_cursor";
                let cursor = format!("{snapshot}.10");
                // Field name and value quotes, the colon, and the comma.
                if packet.to_string().len() + DETAIL_BATCH_FIELD.len() + cursor.len() + 6 <= 2950 {
                    packet[DETAIL_BATCH_FIELD] = json!(cursor);
                }
            }
            emit(packet, hook);
        }
        return Ok(());
    }
    println!(
        "{}",
        json!({"v":1,"tree":tree,"scope":component,"revision":rev,"checkpoint":freshness,"last_event":previous.map(|(_,e)|e),"effect":"unknown"})
    );
    Ok(())
}

fn parse_cursor(cursor: &str) -> Option<(&str, usize)> {
    let (revision, index) = cursor.split_once('.')?;
    if revision.len() != 64
        || !revision
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || (index.len() != 1 && index != "10")
    {
        return None;
    }
    Some((revision, index.parse().ok()?))
}

fn compact_packet(packet: &mut serde_json::Value, limit: usize) {
    let mut omitted = Vec::new();
    for field in [
        "references",
        "native_hook_arrivals",
        "recent_events_newest_first",
        "changed_inputs_since_declaration",
        "related_evidence",
        "declared",
    ] {
        if field == "declared" && !packet["task"].is_object() {
            continue;
        }
        if packet.to_string().len() <= limit - 160 {
            break;
        }
        if packet.as_object_mut().unwrap().remove(field).is_some() {
            omitted.push(field);
        }
    }
    for (field, label) in [
        ("statement", "required_evidence.statement"),
        ("source", "required_evidence.source"),
        ("tested_commit", "required_evidence.tested_commit"),
        ("commit", "required_evidence.commit"),
    ] {
        if packet.to_string().len() <= limit - 220 {
            break;
        }
        if let Some(included) = packet
            .get_mut("task")
            .and_then(|task| task["required_evidence"]["included"].as_array_mut())
        {
            for item in included {
                item.as_object_mut().unwrap().remove(field);
            }
            omitted.push(label);
        }
    }
    if packet.to_string().len() > limit - 220 && packet["task"].is_object() {
        // Keep task and operation identities in the summary. Exact descriptions remain in the private checkpoint.
        if let Some(pending) = packet["task"]["unresolved"].as_array_mut() {
            for operation in pending {
                operation.as_object_mut().unwrap().remove("operation");
            }
            omitted.push("task.unresolved.operation");
        }
        for field in [
            "native_hook_arrivals",
            "last_observed_return",
            "pending_ci",
            "verified_evidence",
        ] {
            packet.as_object_mut().unwrap().remove(field);
        }
    }
    if !omitted.is_empty() {
        packet["details_omitted"] = json!(omitted);
    }
    if packet.to_string().len() > limit {
        let task = &packet["task"];
        *packet = json!({
            "v":3,"tree":packet["tree"],"scope":packet["scope"],"branch":packet["branch"],"head":packet["head"],
            "catalog":packet["catalog"],"repository_key":packet["repository_key"],"observer_protocol":packet["observer_protocol"],
            "checkpoint":packet["checkpoint"],"coverage":packet["coverage"],"snapshot":packet["snapshot"],
            "task_selection":packet["task_selection"],"completeness":"detail_pages_required",
            "task":if task.is_object(){json!({"id":task["id"],"version":task["version"],"status":task["status"],
                "objective":task["objective"],"criteria":task["criteria"],"next":task["next"],"last_verified":task["last_verified"],
                "pending":task["pending"],"unresolved_ids":task["unresolved"].as_array().into_iter().flatten().map(|op| &op["id"]).collect::<Vec<_>>(),
                "required_evidence":task["required_evidence"],"budget":task["budget"],"ci":task["ci"]})}else{packet["task"].clone()},
            "declared":packet["declared"],"pending_ci":packet["pending_ci"],"task_cursor":packet["task_cursor"],"evidence_cursor":packet["evidence_cursor"],
            "details_omitted":["optional_context","task_detail","required_evidence_detail"]
        });
        if packet.to_string().len() > limit && packet["task"].is_object() {
            packet["task"]
                .as_object_mut()
                .unwrap()
                .remove("required_evidence");
            packet["details_omitted"]
                .as_array_mut()
                .unwrap()
                .push(json!("required_evidence.summary"));
        }
    }
}

#[cfg(test)]
mod evidence_tests {
    use super::{ascii_evidence_json, parse_evidence_args};

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn accepts_only_exact_evidence_fields_and_optional_digest() {
        let input = args(&["bridge-01_2", "statement"]);
        assert_eq!(
            parse_evidence_args("auto", &input).unwrap(),
            ("bridge-01_2", "statement", None)
        );
        let sha = "0123456789abcdef".repeat(4);
        let input = args(&["mcp_7", "rationale", &sha]);
        assert_eq!(
            parse_evidence_args("auto", &input).unwrap(),
            ("mcp_7", "rationale", Some(sha.as_str()))
        );
    }

    #[test]
    fn refuses_other_sessions_arity_fields_and_ids() {
        let valid = args(&["record-1", "statement"]);
        for session in ["AUTO", "session", ""] {
            assert!(parse_evidence_args(session, &valid).is_err());
        }
        for items in [
            &[][..],
            &["record-1"][..],
            &["record-1", "statement", "", "extra"][..],
            &["record-1", "Statement"][..],
            &["record-1", "topic"][..],
            &["", "statement"][..],
            &["../record", "statement"][..],
            &["record with spaces", "rationale"][..],
        ] {
            assert!(
                parse_evidence_args("auto", &args(items)).is_err(),
                "{items:?}"
            );
        }
        let invalid = "x".repeat(65);
        assert!(parse_evidence_args("auto", &args(&[&invalid, "statement"])).is_err());
    }

    #[test]
    fn ascii_transport_round_trips_unicode_and_existing_escapes() {
        let text = "\u{041f}\u{0440}\u{043e}\u{0432}\u{0435}\u{0440}\u{043a}\u{0430} \u{1f680} | literal \\u0410 | quote \" | tab\tline\n";
        let packet = serde_json::json!({"schema":1,"evidence":{"text":text},"branch":"\u{0432}\u{0435}\u{0442}\u{043a}\u{0430}"});
        let ascii = ascii_evidence_json(&packet);
        assert!(ascii.is_ascii());
        assert!(ascii.contains(r"\u041f\u0440\u043e"));
        assert!(ascii.contains(r"\ud83d\ude80"));
        assert!(ascii.contains(r"literal \\u0410"));
        let decoded: serde_json::Value = serde_json::from_str(&ascii).unwrap();
        assert_eq!(decoded, packet);
        assert_eq!(decoded["evidence"]["text"].as_str().unwrap().as_bytes(), text.as_bytes());
    }

    #[test]
    fn refuses_noncanonical_digest_before_observation() {
        for sha in [
            "".to_owned(),
            "f".repeat(63),
            "f".repeat(65),
            "A".repeat(64),
            "g".repeat(64),
            format!("{} ", "0".repeat(63)),
        ] {
            assert!(parse_evidence_args("auto", &args(&["record-1", "statement", &sha])).is_err());
        }
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::{ascii_evidence_json, catalogue_packet, parse_catalogue_args, EvidenceWorktree};
    use sha2::{Digest, Sha256};
    use std::{cell::Cell, path::PathBuf};

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|value| (*value).to_owned()).collect()
    }

    fn worktree() -> EvidenceWorktree {
        EvidenceWorktree {
            root: PathBuf::from("fixture/root"),
            private: PathBuf::from("fixture/private"),
            common: PathBuf::from("fixture/common"),
            head: "a".repeat(40) + "\n",
            branch: "fixture-ветка\n".into(),
        }
    }

    #[test]
    fn exact_first_page_and_paired_continuation_arguments() {
        let all = args(&["-"]);
        assert_eq!(parse_catalogue_args("auto", &all).unwrap(), ("-", None, None));
        let prefix = args(&["Topic-prefix_1"]);
        assert_eq!(
            parse_catalogue_args("auto", &prefix).unwrap(),
            ("Topic-prefix_1", None, None)
        );
        let head = "0123456789abcdef0123456789abcdef01234567";
        let next = args(&["Topic-prefix_1", "record-02_1", head]);
        assert_eq!(
            parse_catalogue_args("auto", &next).unwrap(),
            ("Topic-prefix_1", Some("record-02_1"), Some(head))
        );
        let maximal = "x".repeat(64);
        assert!(parse_catalogue_args("auto", &args(&[&maximal, &maximal, head])).is_ok());
    }

    #[test]
    fn refuses_arity_session_noncanonical_head_and_invalid_prefix_or_cursor() {
        for session in ["AUTO", "other", ""] {
            assert!(parse_catalogue_args(session, &args(&["-"])).is_err());
        }
        let head = "a".repeat(40);
        let invalid = "x".repeat(65);
        for values in [
            &[][..],
            &["-", "record"][..],
            &["-", "record", &head, "extra"][..],
            &[""][..],
            &["../topic"][..],
            &["topic with spaces"][..],
            &["topic.*"][..],
            &["тема"][..],
            &[invalid.as_str()][..],
            &["-", "", &head][..],
            &["-", "../record", &head][..],
            &["-", &invalid, &head][..],
        ] {
            assert!(
                parse_catalogue_args("auto", &args(values)).is_err(),
                "{values:?}"
            );
        }
        for invalid_head in [
            "".to_owned(),
            "a".repeat(39),
            "a".repeat(41),
            "A".repeat(40),
            "g".repeat(40),
            "HEAD".into(),
            format!("{} ", "a".repeat(39)),
        ] {
            assert!(parse_catalogue_args("auto", &args(&["-", "record", &invalid_head])).is_err());
        }
    }

    #[test]
    fn invalid_or_hook_requests_never_observe_or_list() {
        for (session, scope, rest, hook) in [
            ("auto", "bridge", args(&["-"]), true),
            ("other", "bridge", args(&["-"]), false),
            ("auto", "unknown", args(&["-"]), false),
            ("auto", "mcp", args(&["-", "unpaired"]), false),
        ] {
            let error = catalogue_packet(
                session,
                scope,
                &rest,
                hook,
                || panic!("invalid request reached observation"),
                |_, _, _, _| panic!("invalid request reached catalogue"),
            );
            assert!(error.is_err());
        }
    }

    #[test]
    fn continuation_head_mismatch_refused_before_catalogue_reader() {
        let observed = Cell::new(0);
        let expected = "b".repeat(40);
        let error = catalogue_packet(
            "auto",
            "bridge",
            &args(&["topic", "record", &expected]),
            false,
            || {
                observed.set(observed.get() + 1);
                Ok(worktree())
            },
            |_, _, _, _| panic!("mismatched HEAD reached catalogue reader"),
        )
        .unwrap_err();
        assert_eq!(observed.get(), 1);
        assert_eq!(error.to_string(), "Catalogue expected HEAD does not match worktree");
    }

    #[test]
    fn checks_entire_worktree_identity_before_emitting_catalogue() {
        for change in 0..5 {
            let observed = Cell::new(0);
            let listed = Cell::new(0);
            let error = catalogue_packet(
                "auto",
                "universal",
                &args(&["-"]),
                false,
                || {
                    let count = observed.get();
                    observed.set(count + 1);
                    let mut identity = worktree();
                    if count == 1 {
                        match change {
                            0 => identity.root.push("other"),
                            1 => identity.private.push("other"),
                            2 => identity.common.push("other"),
                            3 => identity.head = "b".repeat(40) + "\n",
                            4 => identity.branch = "other\n".into(),
                            _ => unreachable!(),
                        }
                    }
                    Ok(identity)
                },
                |head, scope, prefix, after| {
                    listed.set(listed.get() + 1);
                    assert_eq!(head, "a".repeat(40));
                    assert_eq!((scope, prefix, after), ("universal", "-", None));
                    Ok(serde_json::json!({"catalogue_blob":"a".repeat(40),
                                          "prefix":"-","records":[],"next_after":null}))
                },
            )
            .unwrap_err();
            assert_eq!(observed.get(), 2);
            assert_eq!(listed.get(), 1);
            assert_eq!(error.to_string(), "Worktree changed during catalogue retrieval");
        }
    }

    #[test]
    fn exact_outer_packet_uses_bound_revision_and_ascii_json() {
        let identity = worktree();
        let tree = format!("{:x}", Sha256::digest(identity.private.as_os_str().as_encoded_bytes()));
        let reads = Cell::new(0);
        let expected_head = identity.head.trim();
        let catalogue = serde_json::json!({
            "catalogue_blob":"c".repeat(40),
            "prefix":"Topic-prefix",
            "records":[],
            "next_after":null
        });
        let packet = catalogue_packet(
            "auto",
            "mcp",
            &args(&["Topic-prefix", "record-1", expected_head]),
            false,
            || {
                reads.set(reads.get() + 1);
                Ok(worktree())
            },
            |head, scope, prefix, after| {
                assert_eq!(head, expected_head);
                assert_eq!((scope, prefix, after), ("mcp", "Topic-prefix", Some("record-1")));
                Ok(catalogue.clone())
            },
        )
        .unwrap();
        assert_eq!(reads.get(), 2);
        assert_eq!(packet, serde_json::json!({
            "schema":1,"tree":tree,"scope":"mcp",
            "branch":identity.branch.trim(),"head":expected_head,"catalogue":catalogue,
        }));
        let wire = ascii_evidence_json(&packet);
        assert!(wire.is_ascii());
        assert_eq!(serde_json::from_str::<serde_json::Value>(&wire).unwrap(), packet);
    }
}

#[cfg(test)]
mod catalogue_key_tests {
    use super::{ascii_evidence_json, catalogue_key_packet, parse_catalogue_key_args, EvidenceWorktree};
    use sha2::{Digest, Sha256};
    use std::{cell::Cell, path::PathBuf};

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|value| (*value).to_owned()).collect()
    }

    fn worktree() -> EvidenceWorktree {
        EvidenceWorktree {
            root: PathBuf::from("fixture/root"),
            private: PathBuf::from("fixture/private"),
            common: PathBuf::from("fixture/common"),
            head: "a".repeat(40) + "\n",
            branch: "fixture-ветка\n".into(),
        }
    }

    #[test]
    fn exact_key_bytes_without_trim_or_prefix_sentinel() {
        for key in ["-", "Key", "  Mixed Case  ", "src/file_name-v1.rs", "a", "a / ._-"] {
            let input = args(&[key]);
            assert_eq!(parse_catalogue_key_args("auto", &input).unwrap(), (key, None, None));
        }
        let max_key = "x".repeat(128);
        let max_after = "r".repeat(64);
        let head = "0123456789abcdef0123456789abcdef01234567";
        let input = args(&[&max_key, &max_after, head]);
        assert_eq!(
            parse_catalogue_key_args("auto", &input).unwrap(),
            (max_key.as_str(), Some(max_after.as_str()), Some(head))
        );
        let input = args(&["  Mixed Case  ", "rec", head]);
        assert_eq!(
            parse_catalogue_key_args("auto", &input).unwrap(),
            ("  Mixed Case  ", Some("rec"), Some(head))
        );
    }

    #[test]
    fn invalid_key_or_continuation_rejected_without_normalization() {
        for key in ["", " ", "   ", "a\tb", "a\nb", "a*", "a?", "a#b", "a:b",
                    "a\\b", "a\"b", "a'b", "\0key", "ключ", "😀", "a\u{00a0}b"] {
            assert!(parse_catalogue_key_args("auto", &args(&[key])).is_err(), "{key:?}");
        }
        let too_long = "x".repeat(129);
        assert!(parse_catalogue_key_args("auto", &args(&[&too_long])).is_err());
        let head = "a".repeat(40);
        for values in [
            &[][..],
            &["Key", "record"][..],
            &["Key", "record", &head, "extra"][..],
            &["Key", "", &head][..],
            &["Key", "record with spaces", &head][..],
            &["Key", "../record", &head][..],
        ] {
            assert!(parse_catalogue_key_args("auto", &args(values)).is_err(), "{values:?}");
        }
        for invalid_head in ["".to_owned(), "HEAD".into(), "a".repeat(39), "a".repeat(41),
                             "A".repeat(40), "g".repeat(40), format!("{} ", "a".repeat(39))] {
            assert!(parse_catalogue_key_args("auto", &args(&["Key", "rec", &invalid_head])).is_err());
        }
        for session in ["AUTO", "other", ""] {
            assert!(parse_catalogue_key_args(session, &args(&["Key"])).is_err());
        }
    }

    #[test]
    fn key_hook_invalid_request_and_stale_head_never_read_catalogue() {
        for (session, scope, rest, hook) in [
            ("auto", "bridge", args(&["Key"]), true),
            ("other", "bridge", args(&["Key"]), false),
            ("auto", "private", args(&["Key"]), false),
            ("auto", "mcp", args(&["Key*"]), false),
            ("auto", "mcp", args(&["Key", "unpaired"]), false),
        ] {
            let error = catalogue_key_packet(
                session,
                scope,
                &rest,
                hook,
                || panic!("invalid key request reached observation"),
                |_, _, _, _| panic!("invalid key request reached catalogue reader"),
            );
            assert!(error.is_err());
        }

        let observed = Cell::new(0);
        let expected = "b".repeat(40);
        let error = catalogue_key_packet(
            "auto",
            "bridge",
            &args(&[" Key ", "record", &expected]),
            false,
            || {
                observed.set(observed.get()+1);
                Ok(worktree())
            },
            |_, _, _, _| panic!("stale expected HEAD reached key reader"),
        )
        .unwrap_err();
        assert_eq!(observed.get(),1);
        assert_eq!(error.to_string(),"Catalogue expected HEAD does not match worktree");
    }

    #[test]
    fn key_reader_bound_to_exact_worktree_and_no_partial_packet() {
        for change in 0..5 {
            let observed = Cell::new(0);
            let listed = Cell::new(0);
            let error = catalogue_key_packet(
                "auto",
                "universal",
                &args(&[" Mixed Case "]),
                false,
                || {
                    let count = observed.get();
                    observed.set(count + 1);
                    let mut identity = worktree();
                    if count == 1 {
                        match change {
                            0 => identity.root.push("other"),
                            1 => identity.private.push("other"),
                            2 => identity.common.push("other"),
                            3 => identity.head = "b".repeat(40) + "\n",
                            4 => identity.branch = "other\n".into(),
                            _ => unreachable!(),
                        }
                    }
                    Ok(identity)
                },
                |head, scope, key, after| {
                    listed.set(listed.get()+1);
                    assert_eq!(head,"a".repeat(40));
                    assert_eq!((scope,key,after),("universal"," Mixed Case ",None));
                    Ok(serde_json::json!({"catalogue_blob":"a".repeat(40),
                                          "key":key,"records":[],"next_after":null}))
                },
            )
            .unwrap_err();
            assert_eq!(observed.get(),2);
            assert_eq!(listed.get(),1);
            assert_eq!(error.to_string(),"Worktree changed during catalogue retrieval");
        }
    }

    #[test]
    fn key_packet_exact_outer_and_catalogue_selector_echo() {
        let identity = worktree();
        let tree = format!("{:x}", Sha256::digest(identity.private.as_os_str().as_encoded_bytes()));
        let reads = Cell::new(0);
        let expected_head = identity.head.trim();
        let key = " Mixed Case / exact ";
        let payload = serde_json::json!({
            "catalogue_blob":"c".repeat(40),"key":key,"records":[],"next_after":null,
        });
        let packet = catalogue_key_packet(
            "auto",
            "mcp",
            &args(&[key,"record-1",expected_head]),
            false,
            || {
                reads.set(reads.get()+1);
                Ok(worktree())
            },
            |head,scope,raw_key,after| {
                assert_eq!(head,expected_head);
                assert_eq!((scope,raw_key,after),("mcp",key,Some("record-1")));
                Ok(payload.clone())
            },
        )
        .unwrap();
        assert_eq!(reads.get(),2);
        assert_eq!(packet,serde_json::json!({
            "schema":1,"tree":tree,"scope":"mcp",
            "branch":identity.branch.trim(),"head":expected_head,"catalogue":payload,
        }));
        let wire = ascii_evidence_json(&packet);
        assert!(wire.is_ascii());
        assert_eq!(serde_json::from_str::<serde_json::Value>(&wire).unwrap(),packet);
        assert!(packet["catalogue"].get("prefix").is_none());
    }
}
