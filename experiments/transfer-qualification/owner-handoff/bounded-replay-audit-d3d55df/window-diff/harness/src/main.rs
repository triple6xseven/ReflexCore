#![allow(dead_code)]
use serde_json::{json, Value as V};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Count;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(l.size(), Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { System.dealloc(p,l) }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n, Relaxed);
        System.realloc(p,l,n)
    }
}
#[global_allocator] static ALLOC: Count = Count;
mod observer {
    pub fn capture_value() -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        unreachable!("no live Windows enumeration in portable qualification")
    }
}
mod privacy { include!(concat!(env!("OUT_DIR"), "/privacy_in.rs")); }
mod before {
    include!(concat!(env!("OUT_DIR"), "/before.rs"));
    pub(super) fn run_compare(a:&Value,b:&Value)->Result<Value> {compare(a,b)}
}
mod after {
    include!(concat!(env!("OUT_DIR"), "/after.rs"));
    pub(super) fn run_compare(a:&Value,b:&Value)->Result<Value> {compare(a,b)}
}
type Compare = fn(&V, &V) -> Result<V, Box<dyn std::error::Error>>;
fn row(i:usize) -> V {
    json!({"hwnd":format!("0x{:X}", i),"pid":17,"title":"fixture-label",
           "x":i,"y":0,"width":640,"height":480,"active":i==0})
}
fn snap(rows:Vec<V>) -> V { json!({"windows":rows,"timestamp_ms":123}) }
fn result(f:Compare,a:&V,b:&V)->Result<Vec<u8>,String> {
    f(a,b).map(|v|serde_json::to_vec(&v).unwrap()).map_err(|e|e.to_string())
}
fn check(a:&V,b:&V){assert_eq!(result(before::run_compare,a,b),result(after::run_compare,a,b))}
fn variant(mut code:usize)->V {
    let mut rows=Vec::new();
    for i in [3,0,2,1] {
        let v=code%3; code/=3;
        if v>0 {let mut r=row(i);if v==2 {r["x"]=json!(-1);r["active"]=json!(true);}rows.push(r);}
    }
    snap(rows)
}
fn controls(){
    for l in 0..81 { let a=variant(l); for r in 0..81 {check(&a,&variant(r));} }
    let valid=snap(vec![]);let duplicate=snap(vec![row(10),row(10)]);
    for invalid in [V::Null,json!({"windows":11}),snap(vec![json!({})]),snap(vec![json!({"hwnd":7})]),duplicate] {
        check(&invalid,&valid);check(&valid,&invalid);
        assert!(after::run_compare(&invalid,&valid).is_err());
    }
    let mut a=snap(vec![row(0),row(2)]);let mut b=snap(vec![row(0),row(1)]);
    b["windows"][0]["title"]=json!("second-fixture-label");
    b["windows"][0]["pid"]=json!(18);
    a["windows"][0]["future_field"]=json!({"state":[3,7]});
    privacy::sanitize_window_report(&mut a);privacy::sanitize_window_report(&mut b);
    check(&a,&b); let mut out=after::run_compare(&a,&b).unwrap();
    privacy::sanitize_window_diff(&mut out);
    assert!(!out.to_string().contains("fixture-label"));
    assert_eq!(out["changed"][0]["fields"],json!(["pid"]));
    assert_eq!(out["changed"][0]["before"]["future_field"]["state"],json!([3,7]));
    assert_eq!(out["removed"][0]["hwnd"],json!("0x2"));
    assert_eq!(out["added"][0]["hwnd"],json!("0x1"));
}
fn measure(f:Compare,a:&V,b:&V)->[u64;3]{
    let (a0,b0)=(CALLS.load(Relaxed),BYTES.load(Relaxed));
    let t=Instant::now();
    std::hint::black_box(f(std::hint::black_box(a),std::hint::black_box(b)).unwrap());
    [t.elapsed().as_nanos() as u64,(CALLS.load(Relaxed)-a0) as u64,(BYTES.load(Relaxed)-b0) as u64]
}
fn main(){
   controls();
   let mut measurements=Vec::new();
   for size in [32,512] {
     for workload in ["unchanged","sparse","all_changed","disjoint"] {
       let mut a=snap((0..size).map(row).collect());
       let mut b=snap((0..size).map(|i|{
         let mut r=row(if workload=="disjoint"{i+size}else{i});
         if workload=="all_changed" || (workload=="sparse" && i==4) {r["y"]=json!(-7);}
         r}).collect());
       privacy::sanitize_window_report(&mut a);privacy::sanitize_window_report(&mut b);check(&a,&b);
       let mut old=Vec::new();let mut new=Vec::new();
       for t in 0..65 {
         if t%2==0{old.push(measure(before::run_compare,&a,&b));new.push(measure(after::run_compare,&a,&b));}
         else {new.push(measure(after::run_compare,&a,&b));old.push(measure(before::run_compare,&a,&b));}
       }
       old.sort();new.sort();
       assert!(new[32][1]<old[32][1]);
       // Kept deliberately loose: one full clone per unchanged eight-field
       // record breaks this guard even before a second index is counted.
       if size == 32 && workload == "unchanged" {
           assert!(old[32][1] > 128);
           assert!(new[32][1] <= 128);
       }
       measurements.push(json!({"windows":size,"workload":workload,"before":old[32],"after":new[32]}));
     }
   }
   println!("{}",serde_json::to_string_pretty(&json!({"synthetic_equivalent_pairs":6561,"invalid_sides":10,
   "privacy_and_unknown_field_control":true,"metric_columns":["median_comparison_ns","allocation_calls","cumulative_requested_bytes"],
   "trials":65,"measurements":measurements})).unwrap());
}
