use serde_json::{json, Value};
use sha2::{Digest,Sha256};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::hint::black_box;
mod candidate;
static LIVE: AtomicUsize=AtomicUsize::new(0);
static PEAK: AtomicUsize=AtomicUsize::new(0);
static CALLS: AtomicUsize=AtomicUsize::new(0);
static BYTES: AtomicUsize=AtomicUsize::new(0);
fn add(n:usize){let v=LIVE.fetch_add(n,Relaxed)+n; PEAK.fetch_max(v,Relaxed);CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);}
struct A;
unsafe impl GlobalAlloc for A {
 unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){add(l.size());}p}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let p=System.realloc(p,l,n);if !p.is_null(){LIVE.fetch_sub(l.size(),Relaxed);add(n);}p}
}
#[global_allocator] static ALLOC:A=A;
fn old(packet:&Value)->String {
 let mut snapshot_basis=packet.clone();
 snapshot_basis.as_object_mut().unwrap().remove("native_hook_arrivals");
 format!("{:x}",Sha256::digest(snapshot_basis.to_string().as_bytes()))
}
fn new(packet:&Value)->String {candidate::snapshot_digest(packet).unwrap()}
fn fixture(n:usize, seed:usize)->Value {
 let rows: Vec<_>=(0..n).map(|i|json!({"id":format!("synthetic-{:06}",i),"status":if i%3==0{"unverified"}else{"returned"},"path":format!("docs/fixture-{seed}-{i}-🚀\\\"\n.json"),"detail":[null,true,false,-123,1.25,4e-20],"native_hook_arrivals":{"nested":"must stay"}})).collect();
 json!({"v":3,"scope":"universal","revision":"8".repeat(64),"native_hook_arrivals":[["started",123],["returned",456]],"effect":"unknown","task":{"id":"fixture","version":4,"unresolved":rows},"references":["src/main.rs","docs/README.md"],"related_evidence":[{"id":"check","status":"unknown"}],"seed":seed})
}
fn recovery_fixture(changed:usize)->Value {
 let paths: Vec<_>=(0..changed).map(|i|format!("src/synthetic/module-{i:03}/implementation.rs")).collect();
 let refs:Vec<_>=(0..64).map(|i|format!("src/synthetic/ref-{i:02}.rs")).collect();
 let evidence:Vec<_>=(0..6).map(|i|json!({"id":format!("evidence-{i}"),"status":"verified","commit":"3".repeat(40),"source":format!("docs/fixture-{i}.md"),"statement":"A synthetic observation is independently checked. ".repeat(5)})).collect();
 json!({"v":3,"scope":"universal","tree":"1".repeat(64),"session_key":"2".repeat(64),"revision":"3".repeat(64),"checkpoint":"changed","declared":{"objective":"Check generated evidence","next":"Reproduce a synthetic output","source_changed_since_declaration":true},"pending_ci":{"commit":"4".repeat(40),"run_id":"100","outcome":"unknown"},"native_hook_arrivals":[["started",123],["returned",456]],"last_observed_return":"test-returned","unresolved_operation_classes":["build"],"changed_inputs_since_declaration":paths,"recent_events_newest_first":["test-returned","test-started","build-started"],"effect":"unknown","references":refs,"verified_evidence":null,"task_selection":"selected","head":"5".repeat(40),"branch":"fixture","repository_key":"6".repeat(64),"catalog":"7".repeat(40),"observer_protocol":"reflex.context.3","observer_implementation":null,"coverage":"scoped","task":{"id":"fixture","version":4,"status":"active","objective":"Check generated evidence","criteria":"No unknown result becomes success","next":"Reproduce a synthetic output","unresolved":[{"id":"op-1","operation":"review"},{"id":"op-2","operation":"check"},{"id":"op-3","operation":"test"}],"required_evidence":{"included":evidence,"unavailable":[]}},"changes_outside_scope":false})
}
fn clock()->u64{unsafe{let mut ts:libc::timespec=std::mem::zeroed();assert_eq!(libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut ts),0);ts.tv_sec as u64*1_000_000_000+ts.tv_nsec as u64}}
fn measure(f:fn(&Value)->String,p:&Value, reps:usize)->(usize,usize,usize,u64,u64) {
 let base=LIVE.load(Relaxed);PEAK.store(base,Relaxed);CALLS.store(0,Relaxed);BYTES.store(0,Relaxed);drop(black_box(f(black_box(p))));
 let alloc=CALLS.load(Relaxed);let bytes=BYTES.load(Relaxed);let peak=PEAK.load(Relaxed)-base;
 let mut times=Vec::with_capacity(reps);
 for _ in 0..reps {let t=clock();drop(black_box(f(black_box(p))));times.push(clock()-t);}
 times.sort_unstable();(alloc,bytes,peak,times[reps/2],times[(reps*95/100).min(reps-1)])
}
fn main(){
 for i in 0..512 {let mut p=fixture(i%65,i);if i%4==0{p.as_object_mut().unwrap().remove("native_hook_arrivals");}let original=p.clone();assert_eq!(old(&p),new(&p));assert_eq!(p,original);let before=new(&p);p["native_hook_arrivals"]=json!([{"other":i}]);assert_eq!(before,new(&p));p["task"]["version"]=json!(9);assert_ne!(before,new(&p));}
 assert_eq!(old(&json!({})),new(&json!({})));
 assert_eq!(old(&json!({"native_hook_arrivals": [1]})),new(&json!({"native_hook_arrivals": [1]})));
 assert!(candidate::snapshot_digest(&json!([])).is_err());
 println!("shape,rows,wire,old_calls,old_bytes,old_peak,old_p50_ns,old_p95_ns,new_calls,new_bytes,new_peak,new_p50_ns,new_p95_ns");
 for n in [0,1,16,128,384,1024] {let p=fixture(n,42);let reps=if n>128{250}else{1500};let a=measure(old,&p,reps);let b=measure(new,&p,reps);println!("stress,{n},{},{},{},{},{},{},{},{},{},{},{}",p.to_string().len(),a.0,a.1,a.2,a.3,a.4,b.0,b.1,b.2,b.3,b.4);}
 for n in [0,16,128,384] {let p=recovery_fixture(n);assert_eq!(old(&p),new(&p));let b=measure(new,&p,750);let a=measure(old,&p,750);println!("recovery,{n},{},{},{},{},{},{},{},{},{},{},{}",p.to_string().len(),a.0,a.1,a.2,a.3,a.4,b.0,b.1,b.2,b.3,b.4);}

}
