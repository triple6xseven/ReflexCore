use serde_json::{json,Value};
use std::{alloc::{GlobalAlloc, Layout,System},sync::atomic::{AtomicUsize,Ordering::Relaxed},time::Instant,
 cell::RefCell,collections::VecDeque};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
struct Count;
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
static LIVE:AtomicUsize=AtomicUsize::new(0);
static PEAK:AtomicUsize=AtomicUsize::new(0);
fn increase(n:usize){let l=LIVE.fetch_add(n,Relaxed)+n;PEAK.fetch_max(l,Relaxed);}
unsafe impl GlobalAlloc for Count{
 unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(l.size(),Relaxed);increase(l.size());}p}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let q=System.realloc(p,l,n);if !q.is_null(){CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);if n>l.size(){increase(n-l.size())}else{LIVE.fetch_sub(l.size()-n,Relaxed);}}q}
}
#[global_allocator]static ALLOC:Count=Count;
#[derive(Debug,Clone,Copy)]
enum Fault{Cancelled,CancelledUnknown,VerificationFailed,PreconditionFailed,EffectUnknown,FocusLost,Infrastructure}
impl std::fmt::Display for Fault {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"{self:?}")}}
impl std::error::Error for Fault{}
mod input{pub(super)const MAX_STEPS:usize=32768;}
mod task_integrity{
 use super::*;
 pub(super)fn run_id()->String{"ab".repeat(28)}
 pub(super)fn cancelled()->bool{STATE.with(|s|s.borrow().cancelled)}
 pub(super)fn with_evidence<T>(result:Result<T>,saved:Result<()>,_:&'static str)->Result<T>{if result.is_err(){result}else{saved?;result}}
}
#[derive(Default)]
struct Fixture {
 input:String,output:String,dispatches:Vec<Value>,overrides:VecDeque<Option<Outcome>>,report:Option<Value>,cancelled:bool,
 stop_after:Option<usize>,report_fails:bool,session_started:usize,session_closed:usize,readback_count:usize,apply_count:usize,
}
enum Outcome{Response(Value),Error(Fault)}
thread_local!{static STATE:RefCell<Fixture>=RefCell::new(Fixture::default());}
fn save_synthetic_report(report:Value,owned:bool)->Result<()> {
 STATE.with(|s|{let mut x=s.borrow_mut();x.report=Some(json!({"report":report,"owned":owned}));
 if x.report_fails{Err("fixture report write denied".into())}else{Ok(())}})
}
fn response(status:&str,verification:&str,n:usize)->Value {
 // Metric keys emitted by worker and parent in actual dispatch.
 let mut phases=json!({});
 for (i,key) in ["entry_us","com_us","uia_us","discovery_us","operation_us","verification_us","child_private_bytes",
 "child_cpu_us","publishing_us","request_us","resolve_us","spawn_us","startup_from_spawn_us","publish_to_exit_us",
 "response_write_us","exit_us","validate_us","cleanup_us","root_private_bytes","root_cpu_us","concurrent_private_bytes","action_id"].iter().enumerate(){
   phases[*key]=if i%7==0{Value::Null}else{json!(n+i)};
 }
 json!({"schema":"reflexcore.uia.action.v1","status":status,"verification":verification,
   "phases":phases,"window_title":"[private]","matches":[{"name":"[private]","automation_id":"[private]","type":"button"}]})
}
mod uia_actions {
 use super::*;
 pub(super)fn valid_path(s:&str)->bool{s=="0/1"}
 pub(super)mod session{
   use super::*;
   pub(crate)struct Session;
   impl Session {
     pub(crate)fn start(run:&str,hwnd:usize,pid:u32)->Result<Self>{assert_eq!((run,hwnd,pid),(task_integrity::run_id().as_str(),0xaa,42));STATE.with(|s|s.borrow_mut().session_started+=1);Ok(Self)}
     pub(crate)fn close(self)->u128{STATE.with(|s|s.borrow_mut().session_closed+=1);7}
   }
 }
 pub(super)fn dispatch(args:&[String],run:&str,id:usize,pid:Option<u32>,foreground:bool,session:Option<&mut session::Session>)->Result<Value>{
    STATE.with(|s|{
       let mut x=s.borrow_mut();
       let trace=json!({"args":args,"run":run,"id":id,"pid":pid,"foreground":foreground,"session":session.is_some()});
       x.dispatches.push(trace);
       assert_eq!(id,x.dispatches.len());
       if x.cancelled{return Err(Fault::CancelledUnknown.into());}
       if x.stop_after==Some(id){x.cancelled=true;}
       if let Some(Some(overridden))=x.overrides.pop_front(){return match overridden{Outcome::Response(v)=>Ok(v),Outcome::Error(e)=>Err(e.into())};}
       let arg=|k:&str|args.iter().find_map(|s|s.strip_prefix(k)).unwrap_or("");
       let action=arg("--action=");let name=arg("--name=");let value=arg("--value=");
       let execute=args.iter().any(|a|a=="--execute");
       let (status,verification)=match action {
        "inspect"=>("inspected","not_applicable"),
        "set-value"=>{assert!(execute);x.input=value.into();("issued","verified")},
        "invoke"=>{assert!(execute);x.output=x.input.clone();x.apply_count+=1;("issued","not_applicable")},
        "assert-value"=>{assert!(!execute);x.readback_count+=1;if if name=="ReflexCore Input"{&x.input==value}else{&x.output==value}{("assertion_passed","verified")}else{("assertion_failed","failed")}},
        _=>("issued","not_applicable"),
       };
       Ok(response(status,verification,id))
    })
 }
}
#[path="before.rs"]mod before;
#[path="after.rs"]mod after;
type Attempt=fn(Value,&mut Vec<Value>)->(String,String);
type Run=fn(&str,Option<(&str,u32)>,bool)->Result<()>;
fn fixture(steps:Vec<Value>)->String {
 json!({"schema":"reflexcore.flow.v1","name":"owned test","window":"owned fixture","steps":steps}).to_string()
}
fn step(action:&str,name:&str,value:Option<&str>)->Value{
 let mut v=json!({"action":action,"name":name,"retries":0});
 if let Some(value)=value{v["value"]=json!(value);}v
}
fn scenario(f:Run,flow:&str,setup:impl FnOnce(&mut Fixture),owned:bool,target:Option<(&str,u32)>)->Value{
 STATE.with(|s|{let mut x=Fixture::default();setup(&mut x);*s.borrow_mut()=x});
 let result=f(flow,target,owned).err().map(|e|e.to_string());
 STATE.with(|s|{
   let mut x=s.borrow_mut();
   if let Some(r)=&mut x.report{
      for k in ["started_ms","duration_ms"]{r["report"][k]=json!(0);}
      for st in r["report"]["steps"].as_array_mut().unwrap(){st["adapter_us"]=json!(0);st["duration_ms"]=json!(0);}
   }
   json!({"result":result,"report":x.report,"trace":x.dispatches,"input":x.input,"output":x.output,
    "readbacks":x.readback_count,"applies":x.apply_count,"session_started":x.session_started,"session_closed":x.session_closed})
 })
}
fn verify_flow(){
 let demo=fixture(vec![step("set-value","ReflexCore Input",Some("owned payload")),
 step("assert-value","ReflexCore Input",Some("owned payload")),step("invoke","Apply",None),
 step("assert-value","ReflexCore Output",Some("owned payload"))]);
 let only_inspect=fixture(vec![step("inspect","Input",None)]);
 let unsafe_toggle=fixture(vec![step("toggle","Input",None)]);
 let invalid=fixture(vec![step("invoke","Input",Some("forbidden"))]);
 let mut cases=0;
 for (flow,owned,target) in [(&demo,true,Some(("0xAA",42))),(&demo,false,None),
  (&only_inspect,false,Some(("0xAA",42))),(&unsafe_toggle,false,None),(&invalid,false,None)] {
   for scenario_index in 0..11 {
      let setup=|x:&mut Fixture|match scenario_index{
       1=>x.stop_after=Some(4),2=>x.report_fails=true,
       3=>x.overrides.push_back(Some(Outcome::Error(Fault::FocusLost))),
       4=>x.overrides.push_back(Some(Outcome::Error(Fault::CancelledUnknown))),
       5=>x.overrides.push_back(Some(Outcome::Response(json!({"status":"ambiguous","verification":"unknown","phases":null})))),
       6=>{for _ in 0..3{x.overrides.push_back(None);}x.overrides.push_back(Some(Outcome::Response(response("assertion_failed","failed",4))));}
       7=>x.overrides.push_back(Some(Outcome::Response(json!([])))),
       8=>x.overrides.push_back(Some(Outcome::Response(response("action_error","unknown",1)))),
       9=>x.overrides.push_back(Some(Outcome::Response(response("cancelled","unknown",1)))),
       10=>x.stop_after=Some(3),
       _=>(),
      };
      let old=scenario(before::run,flow,setup,owned,target);
      let new=scenario(after::run,flow,setup,owned,target);
      assert_eq!(old,new,"scenario {scenario_index}");
      if flow==&demo && owned && scenario_index==0 {
         assert_eq!(new["result"],Value::Null);assert_eq!(new["output"],"owned payload");assert_eq!(new["readbacks"],2);assert_eq!(new["applies"],1);
         for action in new["trace"].as_array().unwrap(){assert_eq!(action["pid"],42);assert_eq!(action["args"][0],"--hwnd=0xAA");assert_eq!(action["foreground"],false);}
      }
      if flow==&demo && owned && scenario_index==10 {
         assert_eq!(new["result"],"CancelledUnknown");assert_eq!(new["readbacks"],1);assert_eq!(new["applies"],1);
      }
      if flow==&demo && owned && scenario_index==6 {
         assert_eq!(new["result"],"VerificationFailed");
      }
      if flow==&demo && !owned && scenario_index==0 {
         assert_eq!(new["result"],"EffectUnknown");assert_eq!(new["applies"],1);
      }
      if flow==&only_inspect && scenario_index==0 {
         assert_eq!(new["trace"][0]["foreground"],true);
      }
      cases+=1;
   }
 }
 // Retry a safe read-only operation once, never auto-retry a mutating toggle.
 let mut inspect=step("inspect","Input",None);inspect["retries"]=json!(1);
 let mut toggle=step("toggle","Input",None);toggle["retries"]=json!(1);
 for (flow,n) in [(fixture(vec![inspect]),2),(fixture(vec![toggle]),1)]{
   let setup=|x:&mut Fixture|x.overrides.push_back(Some(Outcome::Response(response("not_found","unknown",1))));
   let a=scenario(before::run,&flow,setup,false,None);let b=scenario(after::run,&flow,setup,false,None);
   assert_eq!(a,b);assert_eq!(b["trace"].as_array().unwrap().len(),n);cases+=1;
 }
 // Exercise the trusted fixture worker-session branch in this isolated process.
 std::env::set_var("REFLEXCORE_UIA_WORKER","session");
 for stop in [None,Some(3)]{
   let setup=|x:&mut Fixture|x.stop_after=stop;
   let a=scenario(before::run,&demo,setup,true,Some(("0xAA",42)));
   let b=scenario(after::run,&demo,setup,true,Some(("0xAA",42)));
   assert_eq!(a,b);assert_eq!(b["session_started"],1);assert_eq!(b["session_closed"],1);
   assert!(b["trace"].as_array().unwrap().iter().all(|v|v["session"]==true));cases+=1;
 }
 std::env::remove_var("REFLEXCORE_UIA_WORKER");
 println!("# {cases} exact Flow loops: identical receipt/fault/dispatch arguments/counters/fixture readback after timing normalization");
}
fn verify_attempts(){
 let vals=[None,Some(Value::Null),Some(json!(1)),Some(json!("issued")),Some(json!(["a"])),Some(json!({"k":3}))];
 let mut cases=0;
 for status in &vals {for verify in &vals {for sample in &vals {
   let mut v=json!({});
   for (k,x) in [("status",status),("verification",verify),("phases",sample)]{if let Some(x)=x {v[k]=x.clone();}}
   let (mut a,mut b)=(Vec::new(),Vec::new());
   assert_eq!(before::attempt(v.clone(),&mut a),after::attempt(v,&mut b));assert_eq!(a,b);cases+=1;
 }}}
 for v in [Value::Null,json!(4),json!("s"),json!([])]{
   let(mut a,mut b)=(Vec::new(),Vec::new());
   assert_eq!(before::attempt(v.clone(),&mut a),after::attempt(v,&mut b));assert_eq!(a,b);cases+=1;
 }
 println!("# {cases} exact consumed report controls");
}
#[repr(C)]struct Timespec{sec:std::ffi::c_long,nsec:std::ffi::c_long}
unsafe extern "C"{fn clock_gettime(clock:std::ffi::c_int,ts:*mut Timespec)->std::ffi::c_int;}
fn cpu_ns()->u64{let mut v=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut v)},0);v.sec as u64*1_000_000_000+v.nsec as u64}
fn measure(f:Attempt,items:Vec<Value>)->[u64;5]{
 let mut phases=Vec::with_capacity(items.len()); // common prior report storage, outside counters
 let(c,b,l)=(CALLS.load(Relaxed),BYTES.load(Relaxed),LIVE.load(Relaxed));PEAK.store(l,Relaxed);
 let cpu=cpu_ns();let now=Instant::now();
 let mut statuses=Vec::new();
 for v in items{statuses.push(std::hint::black_box(f(v,&mut phases)));}
 let res=[now.elapsed().as_nanos()as u64,cpu_ns()-cpu,(CALLS.load(Relaxed)-c)as u64,(BYTES.load(Relaxed)-b)as u64,PEAK.load(Relaxed).saturating_sub(l)as u64];
 std::hint::black_box((phases,statuses));res
}
fn bench(){
 println!("attempts,old_p50_ns,new_p50_ns,old_p95_ns,new_p95_ns,old_cpu_p50_ns,new_cpu_p50_ns,old_cpu_p95_ns,new_cpu_p95_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes,old_peak_additional_live_heap,new_peak_additional_live_heap");
 for n in [1,32,256]{
  let(template,)= (response("issued","verified",1),);
  let (mut a,mut b)=(Vec::new(),Vec::new());
  for i in 0..65 {
    let x=vec![template.clone();n];let y=x.clone();
    let(old,new)=if i%2==0{(measure(before::attempt,x),measure(after::attempt,y))}
     else{let new=measure(after::attempt,y);(measure(before::attempt,x),new)};
    a.push(old);b.push(new);
  }
  a.sort_by_key(|r|r[0]);b.sort_by_key(|r|r[0]);print!("{n},{},{},{},{}",a[32][0],b[32][0],a[61][0],b[61][0]);
  for k in 1..5{a.sort_by_key(|r|r[k]);b.sort_by_key(|r|r[k]);print!(",{},{}",a[32][k],b[32][k]);if k==1{print!(",{},{}",a[61][k],b[61][k]);}}
  println!();
 }
}
fn main(){verify_attempts();verify_flow();bench();}
