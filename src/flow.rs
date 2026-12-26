//! ReflexCore 0.1.0: deterministic Observe -> Act -> Verify flow runner.
//! The existing UIA action worker is the only actuator; the flow engine never
//! clicks coordinates or executes arbitrary plan-supplied shell commands.
//! This module intentionally saves no UI labels, selectors, text, or values.

use serde::{Deserialize, Serialize};
use crate::task_integrity::{self, Fault};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod guard;
mod input;
pub(crate) use input::{read_manifest, Inputs};
use input::Prepared;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const REPORT: &str = "data/flow_last_run.json";
const SCHEMA: &str = "reflexcore.flow.v1";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Flow {
    schema: String,
    name: String,
    window: String,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    action: String,
    #[serde(default)]
    window: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    retries: Option<u8>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    max_nodes: Option<usize>,
}

#[derive(Debug, Serialize)]
struct StepReport {
    phases: Vec<serde_json::Value>,
    adapter_us: u128,
    index: usize,
    action: String,
    attempts: usize,
    status: String,
    verification: String,
    duration_ms: u128,
}

#[derive(Debug, Serialize)]
struct FlowReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    execution_run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_close_us: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixture_ready_us: Option<u128>,
    schema: &'static str,
    started_ms: u128,
    duration_ms: u128,
    outcome: &'static str,
    completed_steps: usize,
    total_steps: usize,
    steps: Vec<StepReport>,
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

// Both success and negative evidence must fit the actual UIA operation.
// A malformed response from a mutation is uncertain, not safe to retry.
fn assess_step_reply(action: &str, status: &str, verification: &str) -> (bool, Option<Fault>) {
    match (status, verification) {
        ("inspected", "not_applicable") if action == "inspect" => (true, None),
        ("issued", "not_verified") if is_mutation(action) => (true, None),
        ("issued", "verified") if matches!(action, "focus" | "select" | "toggle" | "set-value") => {
            (true, None)
        }
        ("assertion_passed", "verified") if is_assertion(action) => (true, None),
        ("assertion_failed", "failed") | ("assertion_error", "unknown") if is_assertion(action) => {
            (false, None)
        }
        ("not_found" | "ambiguous" | "scan_incomplete", "not_applicable") => (false, None),
        ("action_error", "not_applicable") => (false, Some(Fault::EffectUnknown)),
        ("focus_lost", "not_applicable") => (false, Some(Fault::FocusLost)),
        ("cancelled", "not_applicable") => (false, Some(Fault::Cancelled)),
        _ => (
            false,
            Some(if is_mutation(action) {
                Fault::EffectUnknown
            } else {
                Fault::Infrastructure
            }),
        ),
    }
}

fn step_transport_fault(action: &str, error: &(dyn Error + 'static)) -> Fault {
    match error.downcast_ref::<Fault>() {
        Some(Fault::CancelledUnknown) if !is_mutation(action) => Fault::Cancelled,
        Some(fault) => *fault,
        None if is_mutation(action) => Fault::EffectUnknown,
        None => Fault::Infrastructure,
    }
}

fn is_assertion(action: &str) -> bool {
    matches!(action, "assert-name" | "assert-value")
}

fn is_mutation(action: &str) -> bool {
    matches!(action, "focus" | "invoke" | "toggle" | "select" | "set-value")
}

fn retry_safe(action: &str) -> bool {
    matches!(action, "inspect" | "assert-name" | "assert-value" | "focus" | "set-value")
}

fn validate(flow: &Flow) -> Result<()> {
    if flow.schema != SCHEMA {
        return Err(format!("Expected schema {SCHEMA}").into());
    }
    if flow.name.trim().is_empty() || flow.window.trim().is_empty() {
        return Err("Flow name/window must not be empty".into());
    }
    if flow.steps.is_empty() {
        return Err("Flow has no steps".into());
    }
    if flow.steps.len() > input::MAX_STEPS {
        return Err("Flow exceeds 32768 steps".into());
    }
    for (idx, step) in flow.steps.iter().enumerate() {
        if !matches!(step.action.as_str(),
            "inspect" | "focus" | "invoke" | "toggle" | "select" |
            "set-value" | "assert-value" | "assert-name") {
            return Err(format!("Step {}: unsupported action", idx + 1).into());
        }
        if step.name.is_none() && step.id.is_none() && step.path.is_none() {
            return Err(format!("Step {}: requires name, id, or path", idx + 1).into());
        }
        if step.window.as_deref().is_some_and(|v| v.trim().is_empty()) {
            return Err(format!("Step {}: empty window override", idx + 1).into());
        }
        if let Some(path) = &step.path {
            if !crate::uia_actions::valid_path(path) {
                return Err(format!("Step {}: invalid UIA path", idx + 1).into());
            }
        }
        if matches!(step.action.as_str(), "set-value" | "assert-value" | "assert-name") != step.value.is_some() {
            return Err(format!("Step {}: expected value is missing or not applicable", idx + 1).into());
        }
        if step.retries.is_some_and(|v| v > 5) {
            return Err(format!("Step {}: retries must be <= 5", idx + 1).into());
        }
        if step.timeout_ms.is_some_and(|v| !(100..=300_000).contains(&v)) {
            return Err(format!("Step {}: timeout_ms must be 100..300000", idx + 1).into());
        }
    }
    Ok(())
}

fn parse_flow(data: &str) -> Result<Flow> {
    let flow: Flow = serde_json::from_str(data)?;
    validate(&flow)?;
    Ok(flow)
}

fn build_action_args(flow: &Flow, step: &Step) -> Vec<String> {
    let mut args = vec!["act".to_owned(), step.window.clone().unwrap_or_else(|| flow.window.clone())];
    if let Some(v) = &step.name { args.push(format!("--name={v}")); }
    if let Some(v) = &step.id { args.push(format!("--id={v}")); }
    if let Some(v) = &step.path { args.push(format!("--path={v}")); }
    if let Some(v) = &step.kind { args.push(format!("--type={v}")); }
    if let Some(v) = &step.value { args.push(format!("--value={v}")); }
    args.push(format!("--action={}", step.action));
    args.push(format!("--timeout-ms={}", step.timeout_ms.unwrap_or(10_000)));
    args.push(format!("--max-nodes={}", step.max_nodes.unwrap_or(0)));
    if is_mutation(&step.action) { args.push("--execute".to_owned()); }
    args
}

// Windows named mutex automatically releases after a crash/kill.
// The kernel object is local to the interactive logon session.
#[link(name="kernel32")]
unsafe extern "system" {
    fn CreateMutexW(attributes:*const std::ffi::c_void, initial_owner:i32, name:*const u16) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(handle:*mut std::ffi::c_void) -> i32;
}
struct FlowLock(*mut std::ffi::c_void);
impl FlowLock {
    fn acquire() -> Result<Self> {
        let name:Vec<u16>="Local\\ReflexCoreFlowLockV053".encode_utf16().chain(std::iter::once(0)).collect();
        let handle=unsafe{CreateMutexW(std::ptr::null(),0,name.as_ptr())};
        if handle.is_null() {return Err("Cannot create flow mutex".into());}
        if unsafe{GetLastError()}==183 {
            unsafe{CloseHandle(handle);}
            return Err("Another flow is active".into());
        }
        Ok(Self(handle))
    }
}
impl Drop for FlowLock {fn drop(&mut self){unsafe{CloseHandle(self.0);}}}

#[derive(PartialEq, Eq, Debug)]
enum PendingEffect { None, Unknown, FixtureOutput }

impl PendingEffect {
    fn observe(&mut self, index: usize, action: &str, verification: &str, owned_fixture: bool) {
        if owned_fixture && index == 3 && action == "assert-value" && verification == "verified" && *self == Self::FixtureOutput {
            *self = Self::None;
        } else if is_mutation(action) && verification != "verified" {
            *self = if owned_fixture && index == 2 && action == "invoke" && *self == Self::None {
                Self::FixtureOutput
            } else { Self::Unknown };
        }
    }

    fn preserve_uncertainty(&self, fault: Fault) -> Fault {
        match (self, fault) {
            (Self::None, _) => fault,
            (_, Fault::Cancelled) => Fault::CancelledUnknown,
            (_, Fault::Infrastructure | Fault::FocusLost) => Fault::EffectUnknown,
            (Self::Unknown, Fault::VerificationFailed) => Fault::EffectUnknown,
            _ => fault,
        }
    }
}

// Keep the previous complete diagnostic visible until the replacement is
// fully written. A short write, flush failure or refused rename must not
// truncate the last report. This does not publish an execution receipt.
fn publish_last_report(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> std::io::Result<()>,
) -> Result<()> {
    let parent = path.parent().ok_or("Missing Flow report directory")?;
    let staged = parent.join(format!(".flow-report-{}.tmp", task_integrity::run_id()));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&staged)?;
    let written = write(&mut file).and_then(|_| file.sync_all());
    // Windows must not retain our own file handle during replacement.
    drop(file);
    let published = written.and_then(|_| fs::rename(&staged, path));
    if published.is_err() {
        let _ = fs::remove_file(&staged);
    }
    published?;
    Ok(())
}

fn failed_step(
    status: &str,
    pending: &PendingEffect,
    index: usize,
    issued_mutation: bool,
    action_fault: Option<Fault>,
) -> Fault {
    let fault = action_fault.unwrap_or(match (status, pending) {
        ("assertion_failed", PendingEffect::FixtureOutput) if index == 3 => {
            Fault::VerificationFailed
        }
        ("assertion_failed", PendingEffect::None) if !issued_mutation => Fault::PreconditionFailed,
        (_, PendingEffect::None) if issued_mutation => Fault::EffectUnknown,
        _ => Fault::Infrastructure,
    });
    let fault =
        if issued_mutation && matches!(fault, Fault::Infrastructure | Fault::PreconditionFailed) {
            Fault::EffectUnknown
        } else {
            fault
        };
    pending.preserve_uncertainty(fault)
}

fn save_report(report: &FlowReport, owned_fixture: bool) -> Result<()> {
    fs::create_dir_all("data")?;
    let bytes = serde_json::to_vec_pretty(report)?;
    publish_last_report(Path::new(REPORT), |file| std::io::Write::write_all(file, &bytes))?;
    if owned_fixture {
        if let Ok(run) = std::env::var("REFLEXCORE_BENCHMARK_RUN_ID") {
            save_benchmark_report(Path::new("data/benchmark-runs"), report, &run)?;
        }
    }
    Ok(())
}

fn finish_report(failure: Option<Fault>, saved: Result<()>) -> Result<()> {
    let result = failure.map_or(Ok(()), |fault| Err(fault.into()));
    task_integrity::with_evidence(result, saved, "Flow report")
}

fn save_benchmark_report(dir: &Path, report: &FlowReport, run: &str) -> Result<()> {
    if run.len() != 32 || !run.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err("Invalid benchmark run ID".into());
    }
    fs::create_dir_all(dir)?;
    let mut payload = serde_json::to_value(report)?;
    payload["run_id"] = serde_json::json!(run);
    let temp = dir.join(format!("{}.tmp", task_integrity::run_id()));
    let result = fs::write(&temp, serde_json::to_vec(&payload)?)
        .and_then(|_| fs::rename(&temp, dir.join(format!("{run}.json"))));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result?;
    Ok(())
}

fn execute_flow(flow: &Flow, fixture: Option<(&str, u32)>, fixture_ready_us: Option<u128>) -> Result<()> {
    let _lock = FlowLock::acquire()?;
    execute_scoped_flow(flow, fixture, fixture.is_some(), fixture_ready_us)
}

fn execute_scoped_flow(flow: &Flow, target: Option<(&str, u32)>, trusted_fixture: bool, fixture_ready_us: Option<u128>) -> Result<()> {
    validate(flow)?;
    let started = Instant::now();
    let run_id = task_integrity::run_id();
    let mut final_report = FlowReport {
        execution_run_id: Some(run_id.clone()),
        session_close_us: None,
        fixture_ready_us,
        schema: "reflexcore.flow.execution.v1",
        started_ms: now_ms(),
        duration_ms: 0,
        outcome: "failed",
        completed_steps: 0,
        total_steps: flow.steps.len(),
        steps: Vec::new(),
    };
    let mut action_id = 0;
    let mut session = if trusted_fixture && std::env::var("REFLEXCORE_UIA_WORKER").as_deref() == Ok("session") {
        let (hwnd, pid) = target.ok_or("Session requires an owned fixture")?;
        Some(crate::uia_actions::session::Session::start(&run_id, usize::from_str_radix(hwnd.trim_start_matches("0x"), 16)?, pid)?)
    } else { None };
    let mut pending = PendingEffect::None;
    let mut has_evidence = false;
    let mut issued_mutation = false;
    for (index, step) in flow.steps.iter().enumerate() {
        let per_step = Instant::now();
        let mut adapter_us = 0;
        let mut phases = Vec::new();
        let mut last_status = "worker_error".to_owned();
        let mut last_verification = "not_applicable".to_owned();
        let attempts_allowed = if retry_safe(&step.action) {
            usize::from(step.retries.unwrap_or(2)) + 1
        } else {
            1 // Never blindly retry an invoke/toggle/select; it may already have happened.
        };
        let mut attempt_count = 0;
        let mut succeeded = false;
        let mut action_fault = None;
        let mut args = build_action_args(flow, step);
        if let Some((hwnd, _)) = target {
            args.remove(1);
            args.insert(1, format!("--hwnd={hwnd}"));
        }
        for attempt in 1..=attempts_allowed {
            attempt_count = attempt;
            action_id += 1;
            let dispatch = Instant::now();
            let response = crate::uia_actions::dispatch(&args[1..], &run_id, action_id,
                target.map(|(_, pid)| pid), target.is_some() && !trusted_fixture, session.as_mut());
            adapter_us += dispatch.elapsed().as_micros();
            match response {
                Ok(response) => {
                    if let Some(sample) = response.get("phases") { phases.push(sample.clone()); }
                    last_status = response["status"].as_str().unwrap_or("invalid_report").to_owned();
                    last_verification = response["verification"].as_str().unwrap_or("invalid_report").to_owned();
                    (succeeded, action_fault) =
                        assess_step_reply(&step.action, &last_status, &last_verification);
                }
                Err(error) => {
                    last_status = "worker_error".to_owned();
                    last_verification = "unknown".to_owned();
                    action_fault = Some(step_transport_fault(&step.action, error.as_ref()));
                }
            }
            if succeeded || action_fault.is_some() { break; }
            if attempt < attempts_allowed && last_status != "ambiguous" {
                thread::sleep(Duration::from_millis(250));
            } else { break; }
        }
        if succeeded {
            // The owned demo's Apply handler copies Input to the independent Output field.
            let trusted_fixture_step = trusted_fixture && match index {
                2 => step.name.as_deref() == Some("Apply"),
                3 => step.name.as_deref() == Some("ReflexCore Output") && step.value == flow.steps[0].value,
                _ => false,
            };
            pending.observe(index, &step.action, &last_verification, trusted_fixture_step);
            issued_mutation |= is_mutation(&step.action);
            has_evidence |= last_verification == "verified";
        }
        final_report.steps.push(StepReport {
            phases,
            adapter_us,
            index: index + 1,
            action: step.action.clone(),
            attempts: attempt_count,
            status: last_status.clone(),
            verification: last_verification.clone(),
            duration_ms: per_step.elapsed().as_millis(),
        });
        println!("[{:02}/{}] {:<13} status={} verification={} tries={}",
            index + 1, flow.steps.len(), step.action, last_status, last_verification, attempt_count);
        if !succeeded {
            final_report.session_close_us = session.take().map(|worker| worker.close());
            final_report.duration_ms = started.elapsed().as_millis();
            let fault = failed_step(&last_status, &pending, index, issued_mutation, action_fault);
            final_report.outcome = match fault {
                Fault::Cancelled | Fault::CancelledUnknown => "cancelled",
                Fault::EffectUnknown => "completed_unverified",
                _ => "failed",
            };
            return finish_report(Some(fault), save_report(&final_report, trusted_fixture));
        }
        final_report.completed_steps += 1;
    }
    final_report.session_close_us = session.take().map(|worker| worker.close());
    final_report.duration_ms = started.elapsed().as_millis();
    if task_integrity::cancelled() {
        final_report.outcome = "cancelled";
        let fault = pending.preserve_uncertainty(Fault::Cancelled);
        return finish_report(Some(fault), save_report(&final_report, trusted_fixture));
    }
    if pending != PendingEffect::None || !has_evidence {
        final_report.outcome = "completed_unverified";
        return finish_report(Some(Fault::EffectUnknown), save_report(&final_report, trusted_fixture));
    }
    final_report.outcome = "passed";
    finish_report(None, save_report(&final_report, trusted_fixture))?;
    println!("[ReflexCore] FLOW PASSED: {} steps, {} ms", flow.steps.len(), final_report.duration_ms);
    println!("[Privacy] Redacted execution report: {REPORT}");
    Ok(())
}

fn fixture_window(pid: Option<u32>) -> Option<String> {
    crate::observer::find_window_handle("ReflexCore Test Window", pid)
}

struct FixtureProcess { child: Child, _job: std::os::windows::io::OwnedHandle }
impl Drop for FixtureProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn demo(execute: bool, count: usize) -> Result<()> {
    let mut flow = parse_flow(include_str!("../examples/smoke_flow.json"))?;
    match count {
        1 => {
            let mut check = flow.steps[1].clone();
            check.value = Some(String::new());
            flow.steps = vec![check];
        }
        4 | 20 | 100 => flow.steps.resize(count, flow.steps[3].clone()),
        _ => return Err("Fixture length must be 1, 4, 20 or 100".into()),
    }
    if !execute {
        println!("[ReflexCore] Demo has {} steps; no changes made.", flow.steps.len());
        println!("[ReflexCore] To run against a temporary test window: flow demo --execute");
        return Ok(());
    }
    execute_demo(&flow)
}

fn execute_demo(flow: &Flow) -> Result<()> {
    let started = Instant::now();
    let (fixture, hwnd) = start_fixture(None, false)?;
    execute_flow(flow, Some((&hwnd, fixture.child.id())), Some(started.elapsed().as_micros()))
}

fn start_fixture(save_to: Option<&Path>, background: bool) -> Result<(FixtureProcess, String)> {
    start_fixture_profile(save_to, background, false)
}

const DISCOVERY_TITLE: &str = "ReflexCore Document Preview Fixture";

pub(crate) fn observe_discovery_fixture() -> Result<serde_json::Value> {
    let _lock = FlowLock::acquire()?;
    let (fixture, hwnd) = start_fixture_profile(None, true, true)?;
    let args = [
        format!("--hwnd={hwnd}"),
        "--name=ReflexCore Output".into(),
        "--action=assert-value".into(),
        "--value=ReflexCore discovery fixture v1".into(),
        "--timeout-ms=1500".into(),
    ];
    let pid = fixture.child.id();
    crate::observer::require_owned_window(DISCOVERY_TITLE, &hwnd, pid)?;
    let run = task_integrity::run_id();
    let reply = crate::uia_actions::dispatch(&args, &run, 1, Some(pid), false, None)?;
    let metrics = serde_json::json!({
        "uia_cpu_us": reply["phases"]["child_cpu_us"],
        "uia_and_parent_sampled_private_bytes": reply["phases"]["concurrent_private_bytes"],
    });
    if !fixture_value_matches(reply)? {
        return Err(Fault::VerificationFailed.into());
    }
    crate::observer::require_owned_window(DISCOVERY_TITLE, &hwnd, pid)?;
    Ok(metrics)
}

fn start_fixture_profile(save_to: Option<&Path>, background: bool, discovery: bool) -> Result<(FixtureProcess, String)> {
    task_integrity::check_cancel()?;
    let title = if discovery { DISCOVERY_TITLE } else { "ReflexCore Test Window" };
    if crate::observer::find_window_handle(title, None).is_some() {
        return Err("A ReflexCore Test Window already exists; close it before demo".into());
    }
    let path = Path::new("tools/ReflexCore-Fixture.ps1");
    if !path.is_file() {
        return Err("Missing test fixture: tools/ReflexCore-Fixture.ps1".into());
    }
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-Sta", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("REFLEXCORE_FIXTURE_SAVE_PATH")
        .env_remove("REFLEXCORE_FIXTURE_BACKGROUND")
        .env_remove("REFLEXCORE_FIXTURE_DISCOVERY");
    if discovery {
        command.env("REFLEXCORE_FIXTURE_DISCOVERY", "1");
    }
    if background {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW.0);
        command.env("REFLEXCORE_FIXTURE_BACKGROUND", "1");
    }
    if let Some(path) = save_to {
        command.env("REFLEXCORE_FIXTURE_SAVE_PATH", path);
    }
    let mut child = command.spawn()?;
    let job = match crate::uia_actions::session::contain(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let mut fixture = FixtureProcess { child, _job: job };
    let started = Instant::now();
    let hwnd = loop {
        task_integrity::check_cancel()?;
        if let Some(hwnd) = crate::observer::find_window_handle(title, Some(fixture.child.id())) { break hwnd; }
        if fixture.child.try_wait()?.is_some() {
            return Err("Windows Forms test fixture exited before opening".into());
        }
        if started.elapsed() > Duration::from_secs(10) {
            return Err("Test fixture did not open within 10 seconds".into());
        }
        thread::sleep(Duration::from_millis(150));
    };
    Ok((fixture, hwnd))
}

const QUALIFICATION_TEXT: &str = "ReflexCore qualification fixture v1";

pub(crate) fn qualify_discovery_fixture<'a>(
    binding: &crate::skill_registry::saved_text::Binding,
    run: &'a str,
    matching_run: &str,
    mismatching_run: &str,
) -> Result<(crate::skill_registry::saved_text::Evidence<'a>, crate::skill_registry::saved_text::Evidence<'a>)> {
    let _lock = FlowLock::acquire()?;
    let control = "ReflexCore negative control v1";
    Ok((discovery_trial(binding, run, matching_run, QUALIFICATION_TEXT, None)?,
        discovery_trial(binding, run, mismatching_run, control, Some(control))?))
}

pub(crate) fn verify_admitted_fixture<'a>(
    binding: &crate::skill_registry::saved_text::Binding,
    run: &'a str,
) -> Result<crate::skill_registry::saved_text::Evidence<'a>> {
    let _lock = FlowLock::acquire()?;
    discovery_trial(binding, run, run, QUALIFICATION_TEXT, None)
}

fn discovery_trial<'a>(
    binding: &crate::skill_registry::saved_text::Binding,
    run: &'a str,
    artifact_run: &str,
    actual: &str,
    negative_control: Option<&str>,
) -> Result<crate::skill_registry::saved_text::Evidence<'a>> {
    task_integrity::check_cancel()?;
    let artifact = FixtureArtifact::new(artifact_run)?;
    let path = artifact.path();
    let (fixture, hwnd) = start_fixture_profile(Some(&path), true, true)?;
    let pid = fixture.child.id();
    let mut session = crate::uia_actions::session::Session::start(
        artifact_run, usize::from_str_radix(hwnd.trim_start_matches("0x"), 16)?, pid)?;
    for (index, (selector, verb)) in [("ReflexCore Input", "set-value"), ("Apply", "invoke")]
        .into_iter().enumerate()
    {
        task_integrity::check_cancel()?;
        crate::observer::require_owned_window(DISCOVERY_TITLE, &hwnd, pid)?;
        let mut args = vec![format!("--hwnd={hwnd}"), format!("--name={selector}"),
            format!("--action={verb}"), "--execute".into(), "--timeout-ms=1500".into()];
        if index == 0 { args.push(format!("--value={actual}")); }
        let reply = crate::uia_actions::dispatch(&args, artifact_run, index + 1, Some(pid), false, Some(&mut session))?;
        match reply["status"].as_str() {
            Some("issued") => (),
            Some("cancelled") => return Err(Fault::Cancelled.into()),
            _ => return Err(Fault::EffectUnknown.into()),
        }
    }
    crate::observer::require_owned_window(DISCOVERY_TITLE, &hwnd, pid)?;
    Ok(binding.qualification_readback(run, artifact_run, QUALIFICATION_TEXT, negative_control)?)
}

enum FixtureCleanup {
    ByPath,
    Preserve,
    Witnessed {
        directory: crate::local_files::Directory,
        source: Option<crate::local_files::FileIdentity>,
    },
}

struct FixtureArtifact(PathBuf, FixtureCleanup);

impl FixtureArtifact {
    fn new(run: &str) -> Result<Self> {
        let dir = crate::skill_registry::saved_text::winforms_folder(run)?;
        fs::create_dir(&dir)?;
        Ok(Self(dir, FixtureCleanup::ByPath))
    }

    fn new_witnessed(run: &str, parent: crate::local_files::Directory) -> Result<Self> {
        let path = crate::skill_registry::saved_text::winforms_folder(run)?;
        let name = path.file_name().and_then(std::ffi::OsStr::to_str)
            .ok_or("Owned fixture directory name is invalid")?;
        let directory = parent.create_child(name)?;
        Ok(Self(directory.path.clone(), FixtureCleanup::Witnessed { directory, source: None }))
    }

    fn finish_setup(&mut self) -> Result<()> {
        let FixtureCleanup::Witnessed { directory, .. } = &mut self.1 else {
            return Err("Missing witnessed fixture directory".into());
        };
        directory.finish_child_setup()?;
        Ok(())
    }

    fn record_source(&mut self, file: &std::fs::File) -> Result<()> {
        let FixtureCleanup::Witnessed { source, .. } = &mut self.1 else {
            return Err("Missing witnessed fixture directory".into());
        };
        *source = Some(crate::local_files::file_identity(file)?);
        Ok(())
    }

    fn path(&self) -> PathBuf {
        self.0.join("saved.txt")
    }
}

impl Drop for FixtureArtifact {
    fn drop(&mut self) {
        let path = self.path();
        match &mut self.1 {
            FixtureCleanup::ByPath => {
                let _ = fs::remove_file(path);
                let _ = fs::remove_dir(&self.0);
            }
            FixtureCleanup::Preserve => {}
            FixtureCleanup::Witnessed { directory, source } => {
                if source.is_some_and(|identity| {
                    crate::local_files::remove_witnessed_file(&path, identity).is_err()
                }) {
                    return;
                }
                let _ = directory.remove_created_child();
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FixtureState {
    Empty,
    Prepared,
    Saved,
}

impl FixtureState {
    fn id(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::Prepared => "prepared",
            Self::Saved => "saved",
        }
    }
}

fn verify_transition<T>(
    ctx: &mut T,
    from: FixtureState,
    to: FixtureState,
    mut observe: impl FnMut(&mut T, FixtureState) -> Result<bool>,
    dispatch: impl FnOnce(&mut T) -> Result<()>,
) -> Result<()> {
    task_integrity::check_cancel()?;
    match observe(ctx, from) {
        Ok(true) => {}
        Ok(false) => return Err(Fault::PreconditionFailed.into()),
        Err(error) => return Err(error),
    }
    task_integrity::check_cancel()?;
    dispatch(ctx)?;
    task_integrity::check_cancel().map_err(|_| Fault::CancelledUnknown)?;
    match observe(ctx, to) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Fault::VerificationFailed.into()),
        Err(error) if matches!(error.downcast_ref::<Fault>(), Some(Fault::Cancelled | Fault::CancelledUnknown)) =>
            Err(Fault::CancelledUnknown.into()),
        Err(_) => Err(Fault::EffectUnknown.into()),
    }
}

pub(crate) fn verified_demo<'a>(background: bool, run: &'a str, composition: Option<&crate::skill_registry::composition::Plan>) -> Result<crate::skill_registry::saved_text::Evidence<'a>> {
    use crate::skill_registry::saved_text::{self, Adapter};
    let start = Instant::now();
    let binding = saved_text::bind(saved_text::ID, 1, Adapter::Winforms, background)?;
    let bind_ns = start.elapsed().as_nanos();
    let measure = std::env::var("REFLEXCORE_SKILL_TIMINGS").as_deref() == Ok("1");
    task_integrity::check_cancel()?;
    let skills = [
        ("prepare-editor", FixtureState::Empty, FixtureState::Prepared, 0),
        ("save-document", FixtureState::Prepared, FixtureState::Saved, 2),
    ];
    let edges = skills.map(|(id, from, to, _)| (id, from.id(), to.id(), 1));
    let planning = Instant::now();
    let plan = crate::agent::plan_edges(FixtureState::Empty.id(), FixtureState::Saved.id(), &edges)?;
    let plan_us = planning.elapsed().as_micros();
    let _lock = FlowLock::acquire()?;
    if let Some(plan)=composition {plan.check_editor()?;}
    let mut artifact = FixtureArtifact::new(run)?;
    if composition.is_some() {
        artifact.1 = FixtureCleanup::Preserve;
    }
    let path = artifact.path();
    let (fixture, hwnd) = start_fixture(Some(&path), background)?;
    let owned = (&*hwnd, fixture.child.id());
    let flow = parse_flow(include_str!("../examples/smoke_flow.json"))?;
    let expected = flow.steps[0].value.as_deref().ok_or("Missing fixture text")?;
    let mut session = if std::env::var("REFLEXCORE_UIA_WORKER").as_deref() == Ok("session") {
        Some(crate::uia_actions::session::Session::start(run, usize::from_str_radix(hwnd.trim_start_matches("0x"), 16)?, owned.1)?)
    } else { None };
    let mut next = 0;
    let mut timings = Vec::new();
    let mut action = |step: &Step| -> Result<serde_json::Value> {
        if let Some(plan)=composition {plan.check_editor()?;}
        if background && !matches!(step.action.as_str(), "set-value" | "invoke" | "assert-value") {
            return Err(Fault::PreconditionFailed.into());
        }
        if fixture_window(Some(owned.1)).as_deref() != Some(owned.0) {
            return Err(Fault::FocusLost.into());
        }
        let mut args = build_action_args(&flow, step);
        args[1] = format!("--hwnd={hwnd}");
        next += 1;
        let started = Instant::now();
        let reply = crate::uia_actions::dispatch(&args[1..], run, next, Some(owned.1), false, session.as_mut())?;
        if measure {
            let phases = &reply["phases"];
            timings.push(serde_json::json!({
                "action": next, "elapsed_us": started.elapsed().as_micros(),
                "spawn_us": phases["spawn_us"], "com_us": phases["com_us"], "uia_us": phases["uia_us"],
                "concurrent_private_bytes": phases["concurrent_private_bytes"], "child_cpu_us": phases["child_cpu_us"],
                "root_cpu_us": phases["root_cpu_us"]
            }));
        }
        Ok(reply)
    };
    let read_saved = || -> Result<bool> {
        match binding.verify_winforms(run, expected) {
            Ok(_) => Ok(true),
            Err(Fault::VerificationFailed) => Ok(false),
            Err(fault) => Err(fault.into()),
        }
    };
    // Both skills use the same owned window. The final effect is checked on disk.
    for index in plan {
        let (_, from, to, step) = skills[index];
        verify_transition(&mut action, from, to, |action, state| {
            if state == FixtureState::Saved {
                return read_saved();
            }
            let mut assertion = flow.steps[1].clone();
            assertion.value = Some(if state == FixtureState::Empty { "" } else { expected }.into());
            fixture_value_matches(action(&assertion)?)
        }, |action| {
            if to == FixtureState::Saved && path.try_exists()? {
                return Err(Fault::PreconditionFailed.into());
            }
            let reply = action(&flow.steps[step]).map_err(|error| {
                error.downcast_ref::<Fault>().copied().unwrap_or(Fault::EffectUnknown)
            })?;
            match reply["status"].as_str() {
                Some("issued") => Ok(()),
                Some("cancelled") => Err(Fault::Cancelled.into()),
                Some("focus_lost") => Err(Fault::FocusLost.into()),
                _ => Err(Fault::EffectUnknown.into()),
            }
        })?;
    }
    let evidence = if let Some(plan)=composition {plan.finish(run, expected)?} else if saved_text::transfer_check_enabled() {
        binding.verify_transfer(run, expected)?
    } else { binding.verify_winforms(run, expected)? };
    if measure {
        println!("{}", serde_json::json!({"schema":"reflexcore.skill.timing.v1", "run_id":run,
            "bind_ns":bind_ns, "plan_us":plan_us, "actions":timings}));
    }
    println!("[ReflexCore] GOAL VERIFIED: two guarded skills and independent file readback");
    Ok(evidence)
}

// This also verifies the admitted saved-text adapter. Keep it in the source
// bound by admission::runtime_fingerprint, not in the Goal-only guard module.
fn fixture_value_matches(reply: serde_json::Value) -> Result<bool> {
    match (reply["status"].as_str(), reply["verification"].as_str()) {
        (Some("assertion_passed"), Some("verified")) => Ok(true),
        (Some("assertion_failed"), Some("failed")) => Ok(false),
        (Some("cancelled"), _) => Err(Fault::Cancelled.into()),
        _ => Err(Fault::EffectUnknown.into()),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ValuePredicate {
    pub(crate) automation_id: String,
    pub(crate) equals: String,
}

pub(crate) struct GoalWindow {
    title: String,
    hwnd: String,
    pid: u32,
    _lock: FlowLock,
}

impl GoalWindow {
    pub(crate) fn bind(title: &str) -> Result<Self> {
        let lock = FlowLock::acquire()?;
        let (hwnd, pid) = Self::resolve(title)?;
        Ok(Self { title: title.into(), hwnd, pid, _lock: lock })
    }

    fn resolve(title: &str) -> Result<(String, u32)> {
        let windows = crate::observer::capture_value()?;
        let mut matches = windows["windows"].as_array().ok_or(Fault::Infrastructure)?
            .iter().filter(|w| w["title"].as_str() == Some(title));
        let window = matches.next().ok_or(Fault::PreconditionFailed)?;
        if matches.next().is_some() || window["active"] != true {
            return Err(Fault::PreconditionFailed.into());
        }
        Ok((
            window["hwnd"].as_str().ok_or(Fault::Infrastructure)?.into(),
            u32::try_from(window["pid"].as_u64().ok_or(Fault::Infrastructure)?)?,
        ))
    }

    pub(crate) fn observe(&self, predicate: &ValuePredicate) -> Result<bool> {
        guard::witnessed_read(
            || {
                let (hwnd, pid) = Self::resolve(&self.title)?;
                if hwnd != self.hwnd || pid != self.pid {
                    return Err(Fault::FocusLost.into());
                }
                task_integrity::check_cancel()
            },
            || {
                let args = [
                    format!("--hwnd={}", self.hwnd), "--action=assert-value".into(),
                    format!("--id={}", predicate.automation_id), format!("--value={}", predicate.equals),
                    "--timeout-ms=2000".into(),
                ];
                let reply = crate::uia_actions::execute_scoped(
                    &args, &task_integrity::run_id(), 1, Some(self.pid), true,
                )?;
                fixture_value_matches(reply)
            },
        )
    }

    pub(crate) fn run_flow(&self, input: &Prepared) -> Result<()> {
        let flow = &input.flow;
        input.check_window(&self.title)?;
        execute_scoped_flow(flow, Some((&self.hwnd, self.pid)), false, None)
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let Some(command) = args.first().map(String::as_str) else {
        return Err("Usage: flow validate <file> | flow run <file> [--execute] | flow demo [--execute]".into());
    };
    match command {
        "demo" => {
            let execute = args.get(1).is_some_and(|s| s == "--execute");
            if args.len() > (if execute { 2 } else { 1 }) {
                return Err("Usage: flow demo [--execute]".into());
            }
            demo(execute, 4)
        }
        "measure-fixture" if args.len() == 3 && args[1] == "--execute" => demo(true, args[2].parse()?),
        "validate" | "run" => {
            let path = args.get(1).ok_or("Expected a JSON flow path")?;
            let execute = args.get(2).is_some_and(|s| s == "--execute");
            if args.len() > (if execute { 3 } else { 2 }) {
                return Err("Usage: flow validate <file> | flow run <file> [--execute]".into());
            }
            if command == "validate" && execute {
                return Err("Validation is read-only; omit --execute".into());
            }
            let flow = parse_flow(&read_manifest(Path::new(path))?)?;
            println!("[ReflexCore] Valid flow: {} steps", flow.steps.len());
            if command == "validate" || !execute {
                println!("[ReflexCore] Preview only. To perform actions: flow run <file> --execute");
                return Ok(());
            }
            execute_flow(&flow, None, None)
        }
        _ => Err("Unknown flow command".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_state_blocks_the_next_skill() {
        let mut dispatches = 0;
        let error = verify_transition(&mut dispatches, FixtureState::Prepared, FixtureState::Saved,
            |_, _| Ok(false), |count| { *count += 1; Ok(()) }).unwrap_err();
        assert!(matches!(error.downcast_ref::<Fault>(), Some(Fault::PreconditionFailed)));
        assert_eq!(dispatches, 0);
    }

    #[test]
    fn report_failure_does_not_change_action_outcome() {
        let unavailable = || -> Result<()> {
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into())
        };
        for fault in [
            Fault::EffectUnknown, Fault::CancelledUnknown, Fault::Cancelled,
            Fault::PreconditionFailed, Fault::VerificationFailed, Fault::FocusLost, Fault::Infrastructure,
        ] {
            for saved in [Ok(()), unavailable()] {
                let error = finish_report(Some(fault), saved).unwrap_err();
                assert_eq!(error.downcast_ref::<Fault>().map(|f| f.code()), Some(fault.code()));
            }
        }
        let failure = finish_report(None, unavailable()).unwrap_err();
        assert!(failure.is::<std::io::Error>());
        assert!(finish_report(None, Ok(())).is_ok());
    }

    struct ReportFixture(PathBuf);

    impl ReportFixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "reflex-flow-report-{}", task_integrity::run_id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn report(&self) -> PathBuf {
            self.0.join("flow_last_run.json")
        }

        fn assert_no_stage(&self) {
            assert!(fs::read_dir(&self.0).unwrap().all(|entry| {
                !entry.unwrap().file_name().to_string_lossy().starts_with(".flow-report-")
            }));
        }
    }

    impl Drop for ReportFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const PREVIOUS_REPORT: &[u8] = br#"{"outcome":"passed","started_ms":1}"#;
    const NEXT_REPORT: &[u8] = br#"{"outcome":"unverified","started_ms":2}"#;

    #[test]
    fn report_short_write_preserves_previous_and_no_stage() {
        use std::io::{Error, ErrorKind, Write};
        let fixture = ReportFixture::new();
        let path = fixture.report();
        fs::write(&path, PREVIOUS_REPORT).unwrap();

        // Write some of the next JSON before returning the simulated
        // short-write error. The independent reader must see the old bytes.
        let error = publish_last_report(&path, |file| {
            file.write_all(&NEXT_REPORT[..12])?;
            assert_eq!(fs::read(&path)?, PREVIOUS_REPORT);
            Err(Error::from(ErrorKind::WriteZero))
        }).unwrap_err();
        assert_eq!(
            error.downcast_ref::<Error>().map(|e| e.kind()),
            Some(ErrorKind::WriteZero)
        );
        assert_eq!(fs::read(&path).unwrap(), PREVIOUS_REPORT);
        fixture.assert_no_stage();

        // On a first run, failed publication must not create even a partial report.
        fs::remove_file(&path).unwrap();
        assert!(publish_last_report(&path, |file| {
            file.write_all(&NEXT_REPORT[..12])?;
            Err(Error::from(ErrorKind::WriteZero))
        }).is_err());
        assert!(!path.exists());
        fixture.assert_no_stage();
    }

    #[test]
    fn successful_report_publication_replaces_only_after_complete_write() {
        use std::io::Write;
        let fixture = ReportFixture::new();
        let path = fixture.report();
        publish_last_report(&path, |file| file.write_all(PREVIOUS_REPORT)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), PREVIOUS_REPORT);

        publish_last_report(&path, |file| {
            file.write_all(&NEXT_REPORT[..12])?;
            assert_eq!(fs::read(&path)?, PREVIOUS_REPORT);
            file.write_all(&NEXT_REPORT[12..])?;
            assert_eq!(fs::read(&path)?, PREVIOUS_REPORT);
            Ok(())
        }).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEXT_REPORT);
        fixture.assert_no_stage();
    }

    #[test]
    fn occupied_report_destination_retains_contents_after_rename_failure() {
        use std::io::Write;
        let fixture = ReportFixture::new();
        let path = fixture.report();
        fs::create_dir(&path).unwrap();
        let marker = path.join("retained");
        fs::write(&marker, b"independent marker").unwrap();

        assert!(publish_last_report(&path, |file| file.write_all(NEXT_REPORT)).is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read(&marker).unwrap(), b"independent marker");
        fixture.assert_no_stage();
    }

    #[cfg(windows)]
    #[test]
    fn reader_denying_delete_preserves_last_report_and_allows_retry() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        let fixture = ReportFixture::new();
        let path = fixture.report();
        fs::write(&path, PREVIOUS_REPORT).unwrap();
        // FILE_SHARE_READ | FILE_SHARE_WRITE, deliberately no SHARE_DELETE.
        let reader = fs::OpenOptions::new().read(true).share_mode(0x3).open(&path).unwrap();
        assert!(publish_last_report(&path, |file| file.write_all(NEXT_REPORT)).is_err());
        assert_eq!(fs::read(&path).unwrap(), PREVIOUS_REPORT);
        fixture.assert_no_stage();
        drop(reader);

        publish_last_report(&path, |file| file.write_all(NEXT_REPORT)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEXT_REPORT);
        fixture.assert_no_stage();
    }

    #[test]
    fn cancellation_of_a_read_preserves_uncertainty_only_for_an_earlier_mutation() {
        let read = step_transport_fault("assert-value", &Fault::CancelledUnknown);
        let write = step_transport_fault("set-value", &Fault::CancelledUnknown);
        assert_eq!(read.code(), Fault::Cancelled.code());
        assert_eq!(write.code(), Fault::CancelledUnknown.code());
        assert_eq!(PendingEffect::None.preserve_uncertainty(read).code(), Fault::Cancelled.code());
        assert_eq!(PendingEffect::Unknown.preserve_uncertainty(read).code(), Fault::CancelledUnknown.code());
    }

    #[test]
    fn later_failure_is_not_a_precondition_refusal_when_an_effect_already_occurred() {
        let confirmed = PendingEffect::None;
        assert_eq!(
            failed_step("assertion_failed", &confirmed, 0, false, None).code(),
            Fault::PreconditionFailed.code()
        );
        assert_eq!(
            failed_step("assertion_failed", &confirmed, 1, true, None).code(),
            Fault::EffectUnknown.code()
        );
        assert_eq!(
            failed_step("not_found", &confirmed, 1, true, None).code(),
            Fault::EffectUnknown.code()
        );
        assert_eq!(
            failed_step(
                "invalid_report",
                &confirmed,
                1,
                true,
                Some(Fault::Infrastructure)
            )
            .code(),
            Fault::EffectUnknown.code()
        );
        assert_eq!(
            failed_step(
                "assertion_failed",
                &PendingEffect::FixtureOutput,
                3,
                true,
                None
            )
            .code(),
            Fault::VerificationFailed.code()
        );
        assert_eq!(
            failed_step("cancelled", &confirmed, 1, true, Some(Fault::Cancelled)).code(),
            Fault::Cancelled.code()
        );
        assert_eq!(
            failed_step(
                "cancelled",
                &PendingEffect::Unknown,
                1,
                true,
                Some(Fault::Cancelled)
            )
            .code(),
            Fault::CancelledUnknown.code()
        );
    }

    #[test]
    fn inconsistent_reply_cannot_authorize_success_or_retry() {
        for (action, status, verification, reason) in [
            ("inspect", "inspected", "verified", Fault::Infrastructure),
            ("invoke", "issued", "verified", Fault::EffectUnknown),
            ("set-value", "issued", "unknown", Fault::EffectUnknown),
            (
                "assert-value",
                "assertion_failed",
                "verified",
                Fault::Infrastructure,
            ),
            (
                "assert-name",
                "assertion_passed",
                "failed",
                Fault::Infrastructure,
            ),
            (
                "inspect",
                "unexpected_status",
                "not_applicable",
                Fault::Infrastructure,
            ),
            (
                "set-value",
                "not_found",
                "invalid_report",
                Fault::EffectUnknown,
            ),
        ] {
            let (success, fault) = assess_step_reply(action, status, verification);
            assert!(!success, "{action}/{status}/{verification}");
            assert_eq!(fault.unwrap().code(), reason.code());
        }
    }

    #[test]
    fn valid_reply_matrix_preserves_actual_worker_results() {
        for (action, status, verification, success) in [
            ("inspect", "inspected", "not_applicable", true),
            ("invoke", "issued", "not_verified", true),
            ("set-value", "issued", "verified", true),
            ("set-value", "issued", "not_verified", true),
            ("toggle", "issued", "verified", true),
            ("select", "issued", "not_verified", true),
            ("focus", "issued", "verified", true),
            ("assert-value", "assertion_passed", "verified", true),
            ("assert-name", "assertion_failed", "failed", false),
            ("assert-value", "assertion_error", "unknown", false),
            ("invoke", "not_found", "not_applicable", false),
            ("inspect", "ambiguous", "not_applicable", false),
            ("set-value", "scan_incomplete", "not_applicable", false),
        ] {
            let (succeeded, fault) = assess_step_reply(action, status, verification);
            assert_eq!(success, succeeded, "{action}/{status}/{verification}");
            assert!(fault.is_none());
        }
        let (_, fault) = assess_step_reply("invoke", "action_error", "not_applicable");
        assert_eq!(fault.unwrap().code(), Fault::EffectUnknown.code());
        let (_, fault) = assess_step_reply("set-value", "focus_lost", "not_applicable");
        assert_eq!(fault.unwrap().code(), Fault::FocusLost.code());
        let (_, fault) = assess_step_reply("assert-value", "cancelled", "not_applicable");
        assert_eq!(fault.unwrap().code(), Fault::Cancelled.code());
    }

    #[test]
    fn lost_effect_evidence_does_not_repeat_dispatch() {
        let mut dispatches = 0;
        let error = verify_transition(&mut dispatches, FixtureState::Prepared, FixtureState::Saved,
            |_, state| {
                if state == FixtureState::Prepared { Ok(true) } else { Err("Unavailable readback".into()) }
            },
            |count| { *count += 1; Ok(()) }).unwrap_err();
        assert!(matches!(error.downcast_ref::<Fault>(), Some(Fault::EffectUnknown)));
        assert_eq!(dispatches, 1);
    }

    #[test]
    fn overlapping_benchmark_reports_keep_their_run_identity() {
        let artifact = FixtureArtifact::new(&task_integrity::run_id()).unwrap();
        let report = FlowReport {
            execution_run_id: None,
            session_close_us: None,
            fixture_ready_us: None,
            schema: "reflexcore.flow.execution.v1", started_ms: 0, duration_ms: 1,
            outcome: "passed", completed_steps: 0, total_steps: 0, steps: vec![],
        };
        let runs = ["0123456789abcdef0123456789abcdef", "abcdef0123456789abcdef0123456789"];
        std::thread::scope(|scope| {
            for run in runs {
                let dir = &artifact.0;
                let report = &report;
                scope.spawn(move || save_benchmark_report(dir, report, run).unwrap());
            }
        });
        for run in runs {
            let path = artifact.0.join(format!("{run}.json"));
            let bytes = fs::read(&path).unwrap();
            fs::remove_file(path).unwrap();
            let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(value["run_id"], run);
        }
    }

    #[test]
    fn unrelated_assertions_cannot_confirm_an_effect() {
        let mut pending = PendingEffect::None;
        pending.observe(2, "invoke", "not_verified", false);
        pending.observe(3, "assert-name", "verified", false);
        pending.observe(4, "set-value", "verified", false);
        assert_eq!(pending, PendingEffect::Unknown);
        assert!(matches!(pending.preserve_uncertainty(Fault::Infrastructure), Fault::EffectUnknown));
        assert!(matches!(pending.preserve_uncertainty(Fault::Cancelled), Fault::CancelledUnknown));
        let mut fixture = PendingEffect::None;
        fixture.observe(2, "invoke", "not_verified", true);
        fixture.observe(3, "assert-value", "failed", true);
        assert_eq!(fixture, PendingEffect::FixtureOutput);
        fixture.observe(3, "assert-value", "verified", true);
        assert_eq!(fixture, PendingEffect::None);
        let mut confirmed = PendingEffect::None;
        confirmed.observe(0, "set-value", "verified", false);
        assert_eq!(confirmed, PendingEffect::None);
    }

    #[test]
    fn witnessed_fixture_owns_directory_at_creation_and_cleans_only_witnessed_contents() {
        let run = task_integrity::run_id();
        let temp = std::env::temp_dir();
        let artifact = FixtureArtifact::new_witnessed(
            &run,
            crate::local_files::Directory::owned_parent(&temp).unwrap(),
        ).unwrap();
        let original = artifact.0.clone();
        let moved = original.with_extension("moved");
        assert!(fs::rename(&original, &moved).is_err());
        assert!(!moved.exists());
        assert!(FixtureArtifact::new_witnessed(
            &run,
            crate::local_files::Directory::owned_parent(&temp).unwrap(),
        ).is_err());
        drop(artifact);
        assert!(!original.exists());
        assert!(!moved.exists());

        let mut artifact = FixtureArtifact::new_witnessed(
            &run,
            crate::local_files::Directory::owned_parent(&temp).unwrap(),
        ).unwrap();
        let mut source = fs::OpenOptions::new().write(true).create_new(true)
            .open(artifact.path()).unwrap();
        artifact.record_source(&source).unwrap();
        std::io::Write::write_all(&mut source, b"owned marker").unwrap();
        drop(source);
        artifact.finish_setup().unwrap();
        assert!(fs::rename(&original, &moved).is_err());
        assert_eq!(fs::read(artifact.path()).unwrap(), b"owned marker");
        let other = original.join("independent.txt");
        fs::write(&other, b"independent marker").unwrap();
        drop(artifact);
        assert!(!original.join("saved.txt").exists());
        assert_eq!(fs::read(&other).unwrap(), b"independent marker");
        fs::remove_file(other).unwrap();
        fs::remove_dir(original).unwrap();
    }

    fn fixture() -> Flow { parse_flow(include_str!("../examples/smoke_flow.json")).unwrap() }

    #[test]
    fn example_is_valid() {
        assert_eq!(fixture().steps.len(), 4);
    }
    #[test]
    fn does_not_allow_shell_actions() {
        let mut f = fixture();
        f.steps[0].action = "powershell".into();
        assert!(validate(&f).is_err());
    }
    #[test]
    fn requires_unique_selector() {
        let mut f = fixture();
        f.steps[0].name = None;
        f.steps[0].id = None;
        f.steps[0].path = None;
        assert!(validate(&f).is_err());
    }
    #[test]
    fn no_unbounded_automatic_retries_of_invoke() {
        assert!(!retry_safe("invoke"));
        assert!(!retry_safe("toggle"));
        assert!(retry_safe("set-value"));
        assert!(retry_safe("assert-value"));
    }
    #[test]
    fn inspect_is_read_only() {
        assert!(!is_mutation("inspect"));
        assert!(!is_mutation("assert-name"));
        assert!(is_mutation("invoke"));
    }
    #[test]
    fn rejects_unknown_json_fields() {
        let bad = r#"{"schema":"reflexcore.flow.v1","name":"x","window":"w","steps":[{"action":"invoke","id":"x","shell":"danger"}]}"#;
        assert!(parse_flow(bad).is_err());
    }
    #[test]
    fn expected_value_is_required_for_assertions() {
        let mut f = fixture();
        f.steps[1].value = None;
        assert!(validate(&f).is_err());
    }
    #[test]
    fn no_sensitive_selectors_in_execution_record() {
        let report = FlowReport {
            execution_run_id: None,
            session_close_us: None,
            fixture_ready_us: None,
            schema: "test", started_ms: 1, duration_ms: 2,
            outcome: "passed", completed_steps: 1, total_steps: 1,
            steps: vec![StepReport {
                index: 1, action: "set-value".into(), attempts: 1,
                status: "issued".into(), verification: "verified".into(), duration_ms: 1, adapter_us: 1000, phases: Vec::new(),
            }],
        };
        let data = serde_json::to_string(&report).unwrap();
        assert!(!data.contains("private@example.com"));
        assert!(!data.contains("name"));
        assert!(data.contains("set-value"));
    }
}

#[path = "world.rs"]
pub(crate) mod world;
