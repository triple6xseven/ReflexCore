
#![allow(dead_code,non_snake_case,non_upper_case_globals,unused_unsafe)]
use serde_json::{json,Value};
use std::{error::Error,fmt,ffi::c_void,rc::Rc,cell::Cell,time::{Instant,Duration}};
type Result<T> = std::result::Result<T,Box<dyn Error>>;
#[derive(Clone,Copy,Debug)] struct ProviderError(bool);
impl fmt::Display for ProviderError {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("synthetic getter fault")}}
impl Error for ProviderError {}
#[derive(Clone,Copy)] struct Code(bool);
impl Code { fn is_ok(self)->bool{self.0} }
impl ProviderError {fn code(self)->Code{Code(self.0)}}
type MockResult<T>=std::result::Result<T,ProviderError>;
struct HWND(*mut c_void);
#[derive(Clone,Copy)] struct Bool(bool);
impl Bool {fn as_bool(self)->bool{self.0}}
const UIA_ValuePatternId:u32=1;
#[derive(Clone)] struct IUIAutomationValuePattern(String);
impl IUIAutomationValuePattern {fn CurrentValue(&self)->MockResult<String>{Ok(self.0.clone())}}
#[derive(Clone)]
struct Node { name:MockResult<String>, name_after:Option<MockResult<String>>, name_reads:Cell<usize>, cancel_on_name:Option<usize>, expire_on_name:Option<usize>, id:MockResult<String>, kind:MockResult<String>,value:String,children:Vec<usize>}
#[derive(Clone)] struct Tree { nodes:Vec<Node>, assertions:Cell<usize>, reads:Cell<usize>}
#[derive(Clone)] struct IUIAutomation(Rc<Tree>);
#[derive(Clone)] struct IUIAutomationElement(Rc<Tree>,usize);
struct IUIAutomationTreeWalker;
impl IUIAutomation {
 fn ElementFromHandle(&self,_:HWND)->MockResult<IUIAutomationElement>{Ok(IUIAutomationElement(self.0.clone(),0))}
 fn RawViewWalker(&self)->MockResult<IUIAutomationTreeWalker>{Ok(IUIAutomationTreeWalker)}
}
impl IUIAutomationElement {
 fn node(&self)->&Node{&self.0.nodes[self.1]}
 fn CurrentAutomationId(&self)->MockResult<String>{self.0.reads.set(self.0.reads.get()+1);self.node().id.clone()}
 fn CurrentName(&self)->MockResult<String>{
    self.0.reads.set(self.0.reads.get()+1);
    let node=self.node();
    let seen=node.name_reads.get();
    node.name_reads.set(seen+1);
    if node.cancel_on_name == Some(seen) {STOPPED.set(true)}
    if node.expire_on_name == Some(seen) {DEADLINE_EXPIRED.set(true)}
    if seen>0 {if let Some(after)=node.name_after.as_ref(){return after.clone()}}
    node.name.clone()
 }
 fn CurrentLocalizedControlType(&self)->MockResult<String>{self.0.reads.set(self.0.reads.get()+1);self.node().kind.clone()}
 fn CurrentIsPassword(&self)->MockResult<Bool>{Ok(Bool(false))}
 fn CurrentIsEnabled(&self)->MockResult<Bool>{Ok(Bool(true))}
 fn GetCurrentPatternAs(&self,_:u32)->MockResult<IUIAutomationValuePattern>{self.0.assertions.set(self.0.assertions.get()+1);Ok(IUIAutomationValuePattern(self.node().value.clone()))}
}
impl IUIAutomationTreeWalker {
 fn GetFirstChildElement(&self,element:&IUIAutomationElement)->MockResult<IUIAutomationElement>{
    element.node().children.first().copied().map(|n|IUIAutomationElement(element.0.clone(),n)).ok_or(ProviderError(true))
 }
 fn GetNextSiblingElement(&self,element:&IUIAutomationElement)->MockResult<IUIAutomationElement>{
    let next=element.0.nodes.iter().find_map(|p|p.children.iter().position(|&n|n==element.1).and_then(|i|p.children.get(i+1)));
    next.copied().map(|n|IUIAutomationElement(element.0.clone(),n)).ok_or(ProviderError(true))
 }
}
thread_local! {
    static STOPPED:Cell<bool>=const{Cell::new(false)};
    static DEADLINE_EXPIRED:Cell<bool>=const{Cell::new(false)};
    static CLOCK:Cell<u64>=const{Cell::new(1)};
}
fn clock_us()->u64 {
    CLOCK.with(|n|{
        let now=if DEADLINE_EXPIRED.get(){n.get().max(1_000_000)}else{n.get()};
        n.set(now+1);
        now
    })
}
fn now_ms()->Result<u64>{Ok(1)}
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

fn capabilities(_:&IUIAutomationElement)->Value{json!({})}
fn apply(_:&IUIAutomationElement,_:&Value,_:&mut Option<u64>)->Result<&'static str>{panic!("mutation forbidden in this inert test")}
mod task_integrity {pub fn cancelled()->bool{super::STOPPED.get()} pub fn task_id()->Option<String>{None}}
mod observer {pub fn window_process(_:*mut std::ffi::c_void)->u32{42} pub fn foreground_window()->*mut std::ffi::c_void{std::ptr::null_mut()}}
mod privacy {pub fn sanitize_uia_report(_:&mut serde_json::Value){}}
mod metrics {pub fn private_bytes()->Option<u64>{None} pub fn cpu_us()->Option<u64>{None}}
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
fn perform(automation: &IUIAutomation, hwnd: usize, req: &Value, entry: u64, com_us: u64, uia_us: u64) -> Result<Value> {
    let fixture_owner = req["fixture_owner"].as_u64().map(u32::try_from).transpose()?;
    let target_window = hwnd as *mut c_void;
    if fixture_owner.is_some_and(|owner| owner != observer::window_process(target_window)) {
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
    let mut cancelled = task_integrity::cancelled();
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
                task_integrity::cancelled,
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
            if task_integrity::cancelled() {
                result["status"] = json!("cancelled");
            } else if req["deadline_us"].as_u64().is_some_and(|deadline| clock_us() >= deadline) {
                return Err("Worker deadline expired".into());
            } else if fixture_owner.is_some_and(|owner| observer::window_process(target_window) != owner)
                || ((req["require_foreground"] == true || (fixture_owner.is_none() && task_integrity::task_id().is_some()))
                    && observer::foreground_window() != target_window) {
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
    privacy::sanitize_uia_report(&mut result);
    if fixture_owner.is_some_and(|owner| observer::window_process(target_window) != owner) {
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
pub(crate) mod tests {
 use super::*;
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


 fn node(name:MockResult<&str>,id:MockResult<&str>,kind:MockResult<&str>,children:Vec<usize>)->Node{
     Node{name:name.map(str::to_owned),name_after:None,name_reads:Cell::new(0),cancel_on_name:None,expire_on_name:None,id:id.map(str::to_owned),kind:kind.map(str::to_owned),value:"expected".into(),children}
 }
 fn run(children:Vec<Node>, req:Value)->(Value,usize,usize){
     STOPPED.set(false);
     DEADLINE_EXPIRED.set(false);
     CLOCK.set(1);
     let mut nodes=vec![node(Ok("root"),Ok("root"),Ok("window"),(1..=children.len()).collect())];
     nodes.extend(children);
     let tree=Rc::new(Tree{nodes,assertions:Cell::new(0),reads:Cell::new(0)});
     let mut request=json!({"name":"ReflexCore Output","action":"assert-value","value":"expected","timeout_ms":1000,"max_nodes":64,"fixture_owner":42,"execute":false});
     request.as_object_mut().unwrap().extend(req.as_object().unwrap().clone());
     let result=perform(&IUIAutomation(tree.clone()),1,&request,0,0,0).unwrap();
     (result,tree.assertions.get(),tree.reads.get())
 }
 fn correct()->Node{node(Ok("ReflexCore Output"),Ok("answer"),Ok("text"),vec![])}
 fn unreadable()->Node{node(Err(ProviderError(false)),Ok("answer"),Ok("text"),vec![])}
 fn wrong()->Node{node(Ok("not output"),Ok("other"),Ok("text"),vec![])}
 fn expected_status(nodes:Vec<Node>,req:Value,status:&str,complete:bool,calls:usize){
    let (result,assertions,reads)=run(nodes,req);
    println!("status={} verification={} complete={} matches={} assertions={assertions} metadata_reads={reads}",result["status"],result["verification"],result["scan_complete"],result["match_count"]);
    assert_eq!(result["status"],status);
    assert_eq!(result["scan_complete"],complete);
    assert_eq!(assertions,calls);
 }
 #[test] fn unreadable_candidate_never_certifies_absence(){
   expected_status(vec![unreadable()],json!({}),"scan_incomplete",false,0);
 }
 #[test] fn unreadable_candidate_never_certifies_unique_verified_match(){
   expected_status(vec![correct(), unreadable()],json!({}),"scan_incomplete",false,0);
 }
 #[test] fn healthy_results_are_unchanged(){
   expected_status(vec![correct(),wrong()],json!({}),"assertion_passed",true,1);
   expected_status(vec![wrong()],json!({}),"not_found",true,0);
   expected_status(vec![correct(),correct()],json!({}),"ambiguous",false,0);
 }
 #[test] fn known_different_constraint_can_still_exclude_metadata_error(){
   // An error in name is irrelevant: the independently verified ID excludes this node.
   let mut n=unreadable();n.id=Ok("other".into());
   expected_status(vec![correct(),n],json!({"automation_id":"answer"}),"assertion_passed",true,1);
 }
 #[test] fn requested_path_metadata_error_is_inconclusive(){
   expected_status(vec![unreadable()],json!({"path":"0/0"}),"scan_incomplete",false,0);
 }

 #[test] fn unreadable_other_requested_metadata_never_certifies_unique_match(){
   let mut unresolved=correct();unresolved.id=Err(ProviderError(false));
   expected_status(vec![correct(),unresolved],json!({"automation_id":"answer"}),"scan_incomplete",false,0);
   let mut unresolved=correct();unresolved.kind=Err(ProviderError(false));
   expected_status(vec![correct(),unresolved],json!({"kind":"text"}),"scan_incomplete",false,0);
 }
 #[test] fn known_later_name_can_exclude_unreadable_id(){
   let mut excluded=wrong();excluded.id=Err(ProviderError(false));
   expected_status(vec![correct(),excluded],json!({"automation_id":"answer"}),"assertion_passed",true,1);
 }

 #[test] fn deadline_does_not_replace_already_confirmed_duplicate_with_retryable_status() {
     let mut second=correct();second.expire_on_name=Some(0);
     expected_status(vec![correct(),second],json!({"deadline_us":100_000}),"ambiguous",false,0);
 }
 #[test] fn closed_target_neither_asserts_nor_issues_inert_action() {
     for property in [1,2]{
         let mut cancelled=correct();cancelled.cancel_on_name=Some(property);
         expected_status(vec![cancelled],json!({}),"cancelled",false,0);
         let mut expired=correct();expired.expire_on_name=Some(property);
         expected_status(vec![expired],json!({"deadline_us":100_000}),"scan_incomplete",false,0);
     }
     let mut changed=correct();changed.name_after=Some(Ok("Another control".into()));
     // apply() panics if this synthetic mutation branch is incorrectly reached.
     expected_status(vec![changed],json!({"action":"invoke","execute":true,"value":null}),"scan_incomplete",false,0);
     let mut unavailable=correct();unavailable.name_after=Some(Err(ProviderError(false)));
     expected_status(vec![unavailable],json!({"action":"set-value","execute":true}),"scan_incomplete",false,0);
 }
 pub(crate) fn report_for_case(case:&str)->(Value,usize){
     let mut req=json!({});
     let nodes=match case {
       "current_name_failure"=>vec![unreadable()],
       "possible_duplicate"=>vec![correct(),unreadable()],
       "direct_metadata_failure"=>{req=json!({"path":"0/0"});vec![unreadable()]},
       "id_failure"=>{req=json!({"automation_id":"answer"});let mut n=correct();n.id=Err(ProviderError(false));vec![correct(),n]},
       "kind_failure"=>{req=json!({"kind":"text"});let mut n=correct();n.kind=Err(ProviderError(false));vec![correct(),n]},
       "ambiguous"=>vec![correct(),correct()],
       "missing"=>vec![wrong()],
       "verified"=>vec![correct(),wrong()],
       "different"=>{let mut n=correct();n.value="different".into();vec![n]},
       "name_changes_during_label"=>{let mut n=correct();n.name_after=Some(Ok("Another control".into()));vec![n]},
       "name_fails_during_label"=>{let mut n=correct();n.name_after=Some(Err(ProviderError(false)));vec![n]},
       _=>panic!("unsupported synthetic case")
     };
     let (result,assertion_calls,_)=run(nodes,req);
     (result,assertion_calls)
 }

}

#[cfg(test)] pub(crate) fn report_for_case(case:&str)->(Value,usize) {
 tests::report_for_case(case)
}
