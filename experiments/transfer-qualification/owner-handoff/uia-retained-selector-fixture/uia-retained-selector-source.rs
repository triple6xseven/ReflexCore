//! ReflexCore 0.0.5: guarded native UIA action engine.
//! The parent supervises a disposable COM worker; mutations require --execute.
//! No broad credential capture, no raw keyboard injection, no arbitrary shell execution.

mod metrics;
pub(crate) mod session;
use metrics::clock_us;
use serde_json::{json, Value};
use std::{
    error::Error,
    ffi::c_void,
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    os::windows::io::AsRawHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    core::BSTR,
    Win32::{
        Foundation::HWND,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize,
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
        },
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationElement,
            IUIAutomationTreeWalker, IUIAutomationInvokePattern,
            IUIAutomationValuePattern, IUIAutomationTogglePattern,
            IUIAutomationSelectionItemPattern, UIA_InvokePatternId,
            UIA_ValuePatternId, UIA_TogglePatternId, UIA_SelectionItemPatternId,
        },
    },
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Debug)]
struct Request {
    window: Option<String>,
    hwnd: Option<usize>,
    name: Option<String>,
    automation_id: Option<String>,
    path: Option<String>,
    kind: Option<String>,
    action: String,
    value: Option<String>,
    execute: bool,
    timeout_ms: u64,
    max_nodes: usize,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            window: None, hwnd: None,
            name: None, automation_id: None, path: None, kind: None,
            action: "inspect".into(), value: None, execute: false,
            timeout_ms: 30_000, max_nodes: 0, // no fixed node cap
        }
    }
}

fn parse_hwnd(text: &str) -> Result<usize> {
    let hex = text.trim().strip_prefix("0x")
        .or_else(|| text.trim().strip_prefix("0X"))
        .unwrap_or(text.trim());
    Ok(usize::from_str_radix(hex, 16)?)
}

fn parse(args: &[String]) -> Result<Request> {
    let mut req = Request::default();
    for arg in args {
        if arg == "--execute" {
            req.execute = true;
        } else if arg == "--active" {
            if req.window.is_some() || req.hwnd.is_some() {
                return Err("--active conflicts with window selection".into());
            }
        } else if let Some(v) = arg.strip_prefix("--hwnd=") {
            if req.window.is_some() || req.hwnd.is_some() {
                return Err("Specify only one window selector".into());
            }
            req.hwnd = Some(parse_hwnd(v)?);
        } else if let Some(v) = arg.strip_prefix("--name=") {
            req.name = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--id=") {
            req.automation_id = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--path=") {
            req.path = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--type=") {
            req.kind = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--action=") {
            req.action = v.into();
        } else if let Some(v) = arg.strip_prefix("--value=") {
            req.value = Some(v.into());
        } else if let Some(v) = arg.strip_prefix("--timeout-ms=") {
            req.timeout_ms = v.parse()?;
        } else if let Some(v) = arg.strip_prefix("--max-nodes=") {
            req.max_nodes = v.parse()?;
        } else if arg.starts_with('-') {
            return Err(format!("Unknown option: {arg}").into());
        } else if req.window.is_none() && req.hwnd.is_none() {
            req.window = Some(arg.clone());
        } else {
            return Err("Unexpected positional argument".into());
        }
    }
    if !matches!(req.action.as_str(), "inspect" | "focus" | "invoke" | "toggle" | "select" | "set-value" | "assert-value" | "assert-name") {
        return Err("--action must be inspect, focus, invoke, toggle, select, set-value, assert-value, or assert-name".into());
    }
    if req.name.is_none() && req.automation_id.is_none() && req.path.is_none() {
        return Err("Provide --name=, --id=, or --path= to identify an element".into());
    }
    if req.timeout_ms < 100 || req.timeout_ms > 300_000 {
        return Err("--timeout-ms must be between 100 and 300000".into());
    }
    if matches!(req.action.as_str(), "set-value" | "assert-value" | "assert-name") && req.value.is_none() {
        return Err("set-value/assert-value/assert-name require --value=...".into());
    }
    if !matches!(req.action.as_str(), "set-value" | "assert-value" | "assert-name") && req.value.is_some() {
        return Err("--value is valid only for set-value/assert-value/assert-name".into());
    }
    if matches!(req.action.as_str(), "inspect" | "assert-value" | "assert-name") && req.execute {
        return Err("inspect is read-only: omit --execute".into());
    }
    if req.path.as_ref().is_some_and(|p| !valid_path(p)) {
        return Err("--path must be a UIA tree path like 0/1/2".into());
    }
    Ok(req)
}

pub(crate) fn valid_path(path: &str) -> bool {
    if path.len() > 192 { return false; }
    let mut segments = path.split('/');
    if segments.next() != Some("0") { return false; }
    let mut depth=0usize;
    for segment in segments {
        depth+=1;
        if depth>32 || segment.is_empty() || !segment.bytes().all(|b| b.is_ascii_digit()) || (segment.len()>1 && segment.starts_with('0')) ||
           !segment.parse::<usize>().is_ok_and(|index|index<=1024) {return false;}
    }
    true
}

fn resolve_window(req: &Request) -> Result<(usize, String)> {
    let observation = crate::observer::capture_value()?;
    let windows = observation["windows"].as_array()
        .ok_or("Observer returned invalid windows")?;

    if let Some(handle) = req.hwnd {
        let found = windows.iter().find(|w| {
            w["hwnd"].as_str().and_then(|s| parse_hwnd(s).ok()) == Some(handle)
        }).ok_or("HWND was not found among visible windows")?;
        return Ok((handle, found["title"].as_str().unwrap_or("").into()));
    }

    let mut candidates: Vec<&Value> = windows.iter().filter(|w| match &req.window {
        Some(title) => w["title"].as_str().is_some_and(|s| {
            s.to_lowercase().contains(&title.to_lowercase())
        }),
        None => w["active"].as_bool() == Some(true),
    }).collect();
    candidates.sort_by_key(|w| {
        let exact = req.window.as_ref().is_some_and(|title| {
            w["title"].as_str().is_some_and(|s| s.to_lowercase() == title.to_lowercase())
        });
        (!exact, w["active"].as_bool() != Some(true))
    });
    let first = candidates.first().ok_or("Window not found. Use 'cargo run -- windows'.")?;
    let hwnd = parse_hwnd(first["hwnd"].as_str().ok_or("Missing HWND")?)?;
    Ok((hwnd, first["title"].as_str().unwrap_or("").into()))
}

fn now_ms() -> Result<u128> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())
}

pub fn run(args: &[String]) -> Result<()> {
    let req = parse(args)?;
    let run_id = crate::task_integrity::run_id();
    let report = execute(args, &run_id, 1, None)?;
    fs::create_dir_all("data")?;
    fs::write("data/uia_last_action.json", serde_json::to_vec_pretty(&report)?)?;
    print_report(&req, &report);
    Ok(())
}

pub(crate) fn execute(args: &[String], run_id: &str, action_id: usize, fixture_owner: Option<u32>) -> Result<Value> {
    execute_scoped(args, run_id, action_id, fixture_owner, false)
}

pub(crate) fn execute_scoped(args: &[String], run_id: &str, action_id: usize, owner: Option<u32>, foreground: bool) -> Result<Value> {
    dispatch(args, run_id, action_id, owner, foreground, None)
}

pub(crate) fn dispatch(args: &[String], run_id: &str, action_id: usize, owner: Option<u32>, foreground: bool, session: Option<&mut session::Session>) -> Result<Value> {
    let entry = clock_us();
    crate::task_integrity::check_cancel()?;
    let req = parse(args)?;
    let resolve = clock_us();
    let (hwnd, window_title) = resolve_window(&req).map_err(|_| crate::task_integrity::Fault::Infrastructure)?;
    let resolved = clock_us();
    crate::task_integrity::check_cancel()?;
    let mut wire = req.to_wire();
    wire["fixture_owner"] = json!(owner);
    wire["require_foreground"] = json!(foreground);
    if let Some(session) = session {
        let prepared = clock_us();
        let mut report = session.dispatch(hwnd, owner, action_id, wire)?;
        report["phases"]["request_us"] = json!(resolve-entry + prepared-resolved);
        report["phases"]["resolve_us"] = json!(resolved-resolve);
        return Ok(report);
    }
    let request = crate::task_integrity::ActionExchange::new(run_id, action_id)?;
    let temp = request.path();
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;
    let mut command = Command::new(std::env::current_exe()?);
    command
        .creation_flags(CREATE_NO_WINDOW.0)
        .arg("uia-act-worker")
        .arg(hwnd.to_string())
        .arg(&temp)
        .arg(request.encode(wire)?)
        .env("REFLEXCORE_UIA_TIMING_ACK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let spawning = clock_us();
    let mut child = command.spawn()?;
    let spawned = clock_us();

    let started = Instant::now();
    let limit = Duration::from_millis(req.timeout_ms.saturating_add(1_500));
    let mut concurrent = None;
    let status = loop {
        if let Some(s) = child.try_wait()? { break s; }
        metrics::sample_pair(&child, &mut concurrent);
        let stopped = crate::task_integrity::cancelled();
        if stopped || started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&temp);
            if stopped { return Err(crate::task_integrity::Fault::CancelledUnknown.into()); }
            return Err("UIA action worker timed out; result may be unknown if an action was already issued".into());
        }
        // Wake on worker exit while keeping the existing cancellation check interval.
        use windows::Win32::Foundation::{HANDLE, WAIT_FAILED};
        use windows::Win32::System::Threading::WaitForSingleObject;
        let wait = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 25) };
        if wait == WAIT_FAILED {
            let error = std::io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("UIA worker wait failed; action outcome unknown: {error}").into());
        }
    };
    if !status.success() && crate::task_integrity::cancelled() {
        return Err(crate::task_integrity::Fault::CancelledUnknown.into());
    }
    if !status.success() {
        let _ = fs::remove_file(&temp);
        let mut err = String::new();
        if let Some(mut stream) = child.stderr.take() {
            let _ = stream.read_to_string(&mut err);
        }
        return Err(format!("UIA action worker failed: {status}. {}", err.trim()).into());
    }

    let exited = clock_us();
    let mut stamp = [0; 8];
    child.stdout.take().ok_or("Missing worker timing pipe")?.read_exact(&mut stamp)?;
    let published = u64::from_le_bytes(stamp);
    let mut report = request.read()?;
    let validated = clock_us();
    drop(request);
    drop(child);
    let m = &mut report["phases"];
    m["request_us"] = json!(resolve-entry + spawning-resolved);
    m["resolve_us"] = json!(resolved-resolve);
    m["spawn_us"] = json!(spawned-spawning);
    m["startup_from_spawn_us"] = json!(m["entry_us"].as_u64().map(|v| v.saturating_sub(spawning)));
    m["publish_to_exit_us"] = json!(m["publishing_us"].as_u64().map(|v| exited.saturating_sub(v)));
    m["response_write_us"] = json!(m["publishing_us"].as_u64().map(|v| published.saturating_sub(v)));
    m["exit_us"] = json!(exited.saturating_sub(published));
    m["validate_us"] = json!(validated-exited);
    m["cleanup_us"] = json!(clock_us()-validated);
    m["root_private_bytes"] = json!(metrics::private_bytes());
    m["root_cpu_us"] = json!(metrics::cpu_us());
    m["concurrent_private_bytes"] = json!(concurrent);
    m["action_id"] = json!(action_id);
    report["window_title"] = json!(window_title);
    report["window_hwnd"] = json!(format!("0x{hwnd:X}"));
    crate::privacy::sanitize_uia_report(&mut report);

    Ok(report)
}

fn print_report(req: &Request, report: &Value) {
    println!("ReflexCore UIA Action Engine 0.0.5");
    println!("Window: {} [{}]", report["window_title"].as_str().unwrap_or(""), report["window_hwnd"].as_str().unwrap_or(""));
    println!("Action: {} | execute: {} | nodes scanned: {} | matches: {}",
        req.action, req.execute, report["nodes_scanned"], report["match_count"]);
    if let Some(arr) = report["matches"].as_array() {
        for m in arr.iter().take(10) {
            println!("  {} | {:?} | id={:?} | type={:?}",
                m["path"].as_str().unwrap_or("?"),
                m["name"].as_str().unwrap_or(""),
                m["automation_id"].as_str().unwrap_or(""),
                m["type"].as_str().unwrap_or(""));
        }
    }
    println!("Result: {} | verification: {}", report["status"], report["verification"]);
    if let Some(error) = report.get("error").and_then(Value::as_str) {
        eprintln!("UIA error: {error}");
    }
    println!("Report: data/uia_last_action.json");
}

impl Request {
    // Encode the request for the isolated worker. Avoid serializing full UIA trees.
    fn to_wire(&self) -> Value {
        json!({
            "name": self.name,
            "automation_id": self.automation_id,
            "path": self.path,
            "kind": self.kind,
            "action": self.action,
            "value": self.value,
            "execute": self.execute,
            "timeout_ms": self.timeout_ms,
            "max_nodes": self.max_nodes,
        })
    }
}

struct ComApartment;
impl ComApartment {
    fn enter() -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()?; }
        Ok(Self)
    }
}
impl Drop for ComApartment {
    fn drop(&mut self) { unsafe { CoUninitialize(); } }
}

struct Frame {
    element: IUIAutomationElement,
    path: String,
}

// A failed property read is not proof of exclusion. Another selected
// property may still conclusively exclude this candidate.
fn match_properties<E>(
    path: &str, req: &Value,
    id: impl FnOnce() -> std::result::Result<String, E>,
    name: impl FnOnce() -> std::result::Result<String, E>,
    kind: impl FnOnce() -> std::result::Result<String, E>,
) -> Option<bool> {
    if req["path"].as_str().is_some_and(|wanted| wanted != path) {
        return Some(false);
    }
    let mut unknown = false;
    if let Some(wanted) = req["automation_id"].as_str() {
        match id() {
            Ok(actual) if actual != wanted => return Some(false),
            Ok(_) => (),
            Err(_) => unknown = true,
        }
    }
    if let Some(wanted) = req["name"].as_str() {
        match name() {
            Ok(actual) if actual.to_lowercase() != wanted.to_lowercase() => return Some(false),
            Ok(_) => (),
            Err(_) => unknown = true,
        }
    }
    if let Some(wanted) = req["kind"].as_str() {
        match kind() {
            Ok(actual) if actual.to_lowercase() != wanted.to_lowercase() => return Some(false),
            Ok(_) => (),
            Err(_) => unknown = true,
        }
    }
    (!unknown).then_some(true)
}

fn matches(element: &IUIAutomationElement, path: &str, req: &Value) -> Option<bool> {
    match_properties(
        path, req,
        || unsafe { element.CurrentAutomationId() }.map(|actual| actual.to_string()),
        || unsafe { element.CurrentName() }.map(|actual| actual.to_string()),
        || unsafe { element.CurrentLocalizedControlType() }.map(|actual| actual.to_string()),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetState {
    Current,
    Cancelled,
    Incomplete,
}

fn recheck_target(
    cancelled: impl Fn() -> bool,
    expired: impl Fn() -> bool,
    probe: impl FnOnce() -> Option<bool>,
) -> TargetState {
    if cancelled() {
        return TargetState::Cancelled;
    }
    if expired() {
        return TargetState::Incomplete;
    }
    let current = probe() == Some(true);
    if cancelled() {
        TargetState::Cancelled
    } else if expired() || !current {
        TargetState::Incomplete
    } else {
        TargetState::Current
    }
}

fn label(element: &IUIAutomationElement, path: &str) -> Value {
    let password = unsafe { element.CurrentIsPassword() }
        .ok().is_some_and(|v| v.as_bool());
    json!({
        "path": path,
        "name": if password { String::from("[password element]") } else {
            unsafe { element.CurrentName() }.map(|v| v.to_string().chars().take(256).collect::<String>()).unwrap_or_default()
        },
        "automation_id": unsafe { element.CurrentAutomationId() }.map(|v| v.to_string()).unwrap_or_default(),
        "type": unsafe { element.CurrentLocalizedControlType() }.map(|v| v.to_string()).unwrap_or_default(),
        "enabled": unsafe { element.CurrentIsEnabled() }.ok().map(|v| v.as_bool()),
        "password": password,
    })
}

fn capabilities(element: &IUIAutomationElement) -> Value {
    json!({
        "focusable": unsafe { element.CurrentIsKeyboardFocusable() }.ok().map(|v| v.as_bool()),
        "invoke": unsafe { element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }.is_ok(),
        "value": unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }.is_ok(),
        "toggle": unsafe { element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }.is_ok(),
        "select": unsafe { element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) }.is_ok(),
    })
}

fn verify_assertion(element: &IUIAutomationElement, request: &Value) -> Result<bool> {
    let expected = request["value"].as_str().ok_or("Missing expected value")?;
    match request["action"].as_str() {
        Some("assert-name") => {
            Ok(unsafe { element.CurrentName()? }.to_string() == expected)
        }
        Some("assert-value") => {
            // Never log or persist the value read from this UI element.
            // Refuse password elements even for read-only comparisons.
            let is_password = unsafe { element.CurrentIsPassword()? }.as_bool();
            if is_password {
                return Err("Cannot assert password field values".into());
            }
            let p: IUIAutomationValuePattern = unsafe {
                element.GetCurrentPatternAs(UIA_ValuePatternId)?
            };
            Ok(unsafe { p.CurrentValue()? }.to_string() == expected)
        }
        _ => Err("Unsupported read-only assertion".into()),
    }
}

fn apply(element: &IUIAutomationElement, request: &Value, readback: &mut Option<u64>) -> Result<&'static str> {
    let action = request["action"].as_str().ok_or("Missing action")?;
    let is_password = unsafe { element.CurrentIsPassword() }
        .ok().is_some_and(|v| v.as_bool());
    let enabled = unsafe { element.CurrentIsEnabled() }
        .ok().is_some_and(|v| v.as_bool());
    if !enabled { return Err("Target element is disabled or its state is unavailable".into()); }
    if action == "set-value" && is_password {
        return Err("Refusing to set a password element via CLI".into());
    }

    match action {
        "focus" => {
            unsafe { element.SetFocus()?; }
            *readback = Some(clock_us());
            Ok(if unsafe { element.CurrentHasKeyboardFocus() }.ok().is_some_and(|v| v.as_bool()) {
                "verified" } else { "not_verified" })
        }
        "invoke" => {
            let p: IUIAutomationInvokePattern = unsafe { element.GetCurrentPatternAs(UIA_InvokePatternId)? };
            unsafe { p.Invoke()?; }
            Ok("not_verified")
        }
        "toggle" => {
            let p: IUIAutomationTogglePattern = unsafe { element.GetCurrentPatternAs(UIA_TogglePatternId)? };
            let before = unsafe { p.CurrentToggleState() }.ok();
            unsafe { p.Toggle()?; }
            *readback = Some(clock_us());
            let after = unsafe { p.CurrentToggleState() }.ok();
            Ok(if before.is_some() && after.is_some() && before != after { "verified" } else { "not_verified" })
        }
        "select" => {
            let p: IUIAutomationSelectionItemPattern = unsafe { element.GetCurrentPatternAs(UIA_SelectionItemPatternId)? };
            unsafe { p.Select()?; }
            *readback = Some(clock_us());
            Ok(if unsafe { p.CurrentIsSelected() }.ok().is_some_and(|v| v.as_bool()) {
                "verified" } else { "not_verified" })
        }
        "set-value" => {
            let value = request["value"].as_str().ok_or("Missing value")?;
            let p: IUIAutomationValuePattern = unsafe { element.GetCurrentPatternAs(UIA_ValuePatternId)? };
            if unsafe { p.CurrentIsReadOnly()? }.as_bool() {
                return Err("Target value is read-only".into());
            }
            unsafe { p.SetValue(&BSTR::from(value))?; }
            *readback = Some(clock_us());
            Ok(if unsafe { p.CurrentValue() }.ok().is_some_and(|v| v.to_string() == value) {
                "verified" } else { "not_verified" })
        }
        _ => Err("Unsupported action".into()),
    }
}

pub fn run_worker(args: &[String]) -> Result<()> {
    let entry = clock_us();
    if args.len() != 3 { return Err("Invalid action worker arguments".into()); }
    let hwnd: usize = args[0].parse()?;
    let output = PathBuf::from(&args[1]);
    let mut request = crate::task_integrity::ActionEnvelope::decode(args[2].as_bytes())?;
    let context = initialize()?;
    request.payload = perform(&context.0, hwnd, &request.payload, entry, context.2, context.3)?;
    let staging = output.with_extension("tmp");
    fs::OpenOptions::new().write(true).create_new(true).open(&staging)
        .and_then(|mut file| std::io::Write::write_all(&mut file, &serde_json::to_vec(&request)?))?;
    fs::rename(staging, output)?;
    if std::env::var_os("REFLEXCORE_UIA_TIMING_ACK").is_some() {
        std::io::Write::write_all(&mut std::io::stdout().lock(), &clock_us().to_le_bytes())?;
    }
    Ok(())
}

fn initialize() -> Result<(IUIAutomation, ComApartment, u64, u64)> {
    let init = clock_us();
    let _com = ComApartment::enter()?;
    let com_ready = clock_us();
    let automation: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?
    };
    let uia_ready = clock_us();
    Ok((automation, _com, com_ready-init, uia_ready-com_ready))
}

fn perform(automation: &IUIAutomation, hwnd: usize, req: &Value, entry: u64, com_us: u64, uia_us: u64) -> Result<Value> {
    let fixture_owner = req["fixture_owner"].as_u64().map(u32::try_from).transpose()?;
    let target_window = hwnd as *mut c_void;
    if fixture_owner.is_some_and(|owner| owner != crate::observer::window_process(target_window)) {
        return Err("Owned UIA fixture disappeared".into());
    }
    let timeout_ms = req["timeout_ms"].as_u64().ok_or("Missing timeout")?;
    let max_nodes = req["max_nodes"].as_u64().ok_or("Missing max_nodes")? as usize;
    let started = Instant::now();
    let discovery_start = clock_us();
    let root = unsafe { automation.ElementFromHandle(HWND(hwnd as *mut c_void))? };
    let walker: IUIAutomationTreeWalker = unsafe { automation.RawViewWalker()? };

    // The root is already enumerated. Reserve capacity before requesting
    // another child or sibling, including siblings skipped by a direct path.
    let mut enumerated = 1usize;
    let budget_used = |n: usize| (max_nodes != 0 && n >= max_nodes)
        || started.elapsed() >= Duration::from_millis(timeout_ms);
    let mut interrupted = false;

    // Addressed path only: walk that path directly, no full-tree scan.
    let direct = req["path"].as_str().map(|path| {
        let mut current=root.clone();
        for ordinal in path.split('/').skip(1) {
            let index:usize=ordinal.parse().map_err(|_| "Bad path index")?;
            if index > 1024 { return Err("Bad path index".into()); }
            for hop in 0..=index {
                if budget_used(enumerated) {
                    interrupted = true;
                    break;
                }
                current = if hop == 0 {
                    unsafe { walker.GetFirstChildElement(&current) }.map_err(|_| "Path child not found")?
                } else {
                    unsafe { walker.GetNextSiblingElement(&current) }.map_err(|_| "Path sibling not found")?
                };
                enumerated += 1;
            }
            if interrupted { break; }
        }
        Ok::<IUIAutomationElement,Box<dyn Error>>(current)
    }).transpose()?;
    let path_only=direct.is_some();
    let mut stack = vec![Frame { element: direct.unwrap_or(root), path: req["path"].as_str().unwrap_or("0").into() }];
    let mut scanned: usize = 0;
    let mut found: usize = 0;
    let mut samples: Vec<Value> = Vec::new();
    let mut target: Option<Frame> = None;
    while let Some(frame) = stack.pop() {
        if interrupted || started.elapsed() >= Duration::from_millis(timeout_ms) {
            interrupted = true; break;
        }
        if max_nodes != 0 && scanned >= max_nodes {
            interrupted = true; break;
        }
        scanned += 1;
        match matches(&frame.element, &frame.path, &req) {
            Some(true) => {
                found += 1;
                if samples.len() < 20 { samples.push(label(&frame.element, &frame.path)); }
                if found == 1 {
                    target = Some(Frame { element: frame.element.clone(), path: frame.path.clone() });
                }
            }
            Some(false) => (),
            None => {
                interrupted = true;
                break;
            }
        }
        if found > 1 { break; } // never act on ambiguous selection
        if path_only { break; } // O(depth), not O(total UIA nodes)

        let siblings = stack.len();
        loop {
            if budget_used(enumerated) {
                interrupted = true;
                break;
            }
            let ordinal = stack.len() - siblings;
            let next = if ordinal == 0 {
                unsafe { walker.GetFirstChildElement(&frame.element) }
            } else {
                unsafe { walker.GetNextSiblingElement(&stack[stack.len() - 1].element) }
            };
            match next {
                Ok(element) => {
                    enumerated += 1;
                    stack.push(Frame { element, path: format!("{}/{}", frame.path, ordinal) });
                }
                // windows-rs represents a successful null interface as an
                // empty error. A failing provider cannot prove uniqueness.
                Err(e) if e.code().is_ok() => break,
                Err(_) => {
                    interrupted = true;
                    break;
                }
            }
        }
        if interrupted { break; }
        stack[siblings..].reverse();
    }

    let discovered = clock_us();
    let expired = || started.elapsed() >= Duration::from_millis(timeout_ms)
        || req["deadline_us"].as_u64().is_some_and(|deadline| clock_us() >= deadline);
    let mut cancelled = crate::task_integrity::cancelled();
    // A confirmed duplicate already refuses execution. Preserve that
    // ambiguity instead of relabeling it as a retryable timeout.
    if found <= 1 {
        interrupted |= expired();
    }
    let mut selected_capabilities = None;
    if !cancelled && !interrupted && found == 1 {
        if let Some(frame) = target.as_ref() {
            selected_capabilities = Some(capabilities(&frame.element));
            // The retained element must still satisfy the selected properties
            // after discovery. A diagnostic label is not an identity witness.
            match recheck_target(
                crate::task_integrity::cancelled,
                expired,
                || matches(&frame.element, &frame.path, req),
            ) {
                TargetState::Current => (),
                TargetState::Cancelled => cancelled = true,
                TargetState::Incomplete => interrupted = true,
            }
        } else {
            interrupted = true;
        }
    }
    let mut readback = None;
    let mut result = json!({
        "schema": "reflexcore.uia.action.v1",
        "timestamp_ms": now_ms()?,
        "nodes_scanned": scanned,
        "nodes_enumerated": enumerated,
        "match_count": found,
        "matches": samples,
        "status": "not_executed",
        "verification": "not_applicable",
        "scan_complete": !cancelled && !interrupted && found <= 1,
    });
    if cancelled {
        result["status"] = json!("cancelled");
    } else if interrupted {
        result["status"] = json!("scan_incomplete");
    } else if found == 0 {
        result["status"] = json!("not_found");
    } else if found > 1 {
        result["status"] = json!("ambiguous");
    } else if let Some(ref frame) = target {
        let element = &frame.element;
        result["capabilities"] = selected_capabilities.ok_or("Missing verified target capabilities")?;
        if req["action"].as_str() == Some("inspect") {
            result["status"] = json!("inspected");
        } else if matches!(req["action"].as_str(), Some("assert-value" | "assert-name")) {
            readback = Some(clock_us());
            match verify_assertion(element, &req) {
                Ok(true) => {
                    result["status"] = json!("assertion_passed");
                    result["verification"] = json!("verified");
                }
                Ok(false) => {
                    result["status"] = json!("assertion_failed");
                    result["verification"] = json!("failed");
                }
                Err(_) => {
                    // Provider failures may contain private UI strings; do not persist them.
                    result["status"] = json!("assertion_error");
                    result["verification"] = json!("unknown");
                }
            }
        } else if req["execute"].as_bool() != Some(true) {
            result["status"] = json!("dry_run");
        } else {
            if crate::task_integrity::cancelled() {
                result["status"] = json!("cancelled");
            } else if req["deadline_us"].as_u64().is_some_and(|deadline| clock_us() >= deadline) {
                return Err("Worker deadline expired".into());
            } else if fixture_owner.is_some_and(|owner| crate::observer::window_process(target_window) != owner)
                || ((req["require_foreground"] == true || (fixture_owner.is_none() && crate::task_integrity::task_id().is_some()))
                    && crate::observer::foreground_window() != target_window) {
                result["status"] = json!("focus_lost");
            } else {
                match apply(element, req, &mut readback) {
                    Ok(verified) => {
                        result["status"] = json!("issued");
                        result["verification"] = json!(verified);
                    }
                    Err(err) => {
                        result["status"] = json!("action_error");
                        result["error"] = json!(err.to_string());
                    }
                }
            }
        }
    }
    result["duration_ms"] = json!((started.elapsed().as_micros() + u128::from(com_us + uia_us)) / 1000);
    crate::privacy::sanitize_uia_report(&mut result);
    if fixture_owner.is_some_and(|owner| crate::observer::window_process(target_window) != owner) {
        return Err("Owned UIA target changed during action".into());
    }
    result["phases"] = json!({
        "entry_us":entry, "com_us":com_us, "uia_us":uia_us,
        "discovery_us":discovered-discovery_start, "operation_us":readback.unwrap_or_else(clock_us)-discovered,
        "verification_us":readback.map(|t| clock_us()-t),
        "child_private_bytes":metrics::private_bytes(), "child_cpu_us":metrics::cpu_us(),
        "publishing_us":clock_us()
    });
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn argv(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn selector_property_errors_neither_match_nor_exclude_a_candidate() {
        let request = json!({"automation_id":"ID", "name":"Output", "kind":"Edit"});
        let id = || Ok::<String, ()>("ID".into());
        let name = || Ok::<String, ()>("output".into());
        let kind = || Ok::<String, ()>("edit".into());
        let unavailable = || Err::<String, ()>(());
        assert_eq!(match_properties("0", &request, id, name, kind), Some(true));
        assert_eq!(match_properties("0", &request, unavailable, name, kind), None);
        assert_eq!(match_properties("0", &request, id, unavailable, kind), None);
        assert_eq!(match_properties("0", &request, id, name, unavailable), None);
    }

    #[test]
    fn selector_known_exclusions_and_missing_constraints_need_no_more_reads() {
        let request = json!({"automation_id":"ID", "name":"Output", "kind":"Edit"});
        let unavailable = || Err::<String, ()>(());
        let wrong = || Ok::<String, ()>("Other".into());
        let unread = || -> std::result::Result<String, ()> {
            panic!("a known exclusion must stop property reads")
        };
        assert_eq!(match_properties("0", &request, wrong, unread, unread), Some(false));
        // A later known mismatch can definitively exclude a candidate
        // despite an earlier getter failure.
        assert_eq!(match_properties("0", &request, unavailable, wrong, unread), Some(false));
        assert_eq!(
            match_properties("0/2", &json!({"path":"0/1", "name":"Output"}), unread, unread, unread),
            Some(false)
        );
        assert_eq!(match_properties("0", &json!({}), unread, unread, unread), Some(true));
    }

    #[test]
    fn retained_target_respects_cancellation_and_deadline_before_readback() {
        use std::cell::Cell;
        let cancelled = Cell::new(true);
        let expired = Cell::new(false);
        let unread = || -> Option<bool> { panic!("closed selection must not query the provider") };
        assert_eq!(
            recheck_target(|| cancelled.get(), || expired.get(), unread),
            TargetState::Cancelled
        );
        cancelled.set(false);
        expired.set(true);
        assert_eq!(
            recheck_target(|| cancelled.get(), || expired.get(), unread),
            TargetState::Incomplete
        );
        expired.set(false);
        assert_eq!(
            recheck_target(|| cancelled.get(), || expired.get(), || {
                cancelled.set(true);
                Some(true)
            }),
            TargetState::Cancelled
        );
        cancelled.set(false);
        assert_eq!(
            recheck_target(|| cancelled.get(), || expired.get(), || {
                expired.set(true);
                Some(true)
            }),
            TargetState::Incomplete
        );
        expired.set(false);
        for finding in [None, Some(false)] {
            assert_eq!(recheck_target(|| false, || false, || finding), TargetState::Incomplete);
        }
        assert_eq!(recheck_target(|| false, || false, || Some(true)), TargetState::Current);
    }

    #[test]
    fn assert_value_is_read_only_and_accepted() {
        let req = parse(&argv(&["Fixture", "--name=Input", "--action=assert-value", "--value=x"])).unwrap();
        assert!(!req.execute);
        assert_eq!(req.action, "assert-value");
    }

    #[test]
    fn assertion_cannot_request_execute() {
        assert!(parse(&argv(&["Fixture", "--name=Input", "--action=assert-name", "--value=x", "--execute"])).is_err());
    }
    #[test]
    fn needs_unique_selector() {
        assert!(parse(&argv(&["Settings", "--action=focus"])).is_err());
    }
    #[test]
    fn action_must_be_supported() {
        assert!(parse(&argv(&["Settings", "--name=Back", "--action=delete-all"])).is_err());
    }
    #[test]
    fn dry_run_by_default() {
        let req = parse(&argv(&["Settings", "--name=Back", "--action=focus"])).unwrap();
        assert!(!req.execute);
    }
    #[test]
    fn no_fixed_element_count_limit() {
        let req = parse(&argv(&["Settings", "--name=Back", "--max-nodes=0"])).unwrap();
        assert_eq!(req.max_nodes, 0);
    }
    #[test]
    fn path_is_validated() {
        assert!(valid_path("0/1/2"));
        assert!(valid_path("0/0/2"));
        assert!(!valid_path("0/1025"));
        assert!(!valid_path("0/+1"));
        assert!(!valid_path("../2"));
    }
    #[test]
    fn value_requires_explicit_argument() {
        assert!(parse(&argv(&["Settings", "--name=Search", "--action=set-value"])).is_err());
    }
    #[test]
    fn rejects_short_timeout() {
        assert!(parse(&argv(&["Settings", "--name=Back", "--timeout-ms=10"])).is_err());
    }
}
