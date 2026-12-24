#![allow(dead_code,unused_imports)]
mod before; mod after;
use serde_json::{json, Value};
use std::{alloc::{GlobalAlloc, Layout, System}, sync::atomic::{AtomicU64, Ordering::Relaxed}, time::Duration, hint::black_box};
struct Measured;
static LIVE: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);
static ALLOC: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Measured {
 unsafe fn alloc(&self,l:Layout)->*mut u8 { let p=System.alloc(l); if !p.is_null(){let n=l.size() as u64;ALLOC.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed); PEAK.fetch_max(LIVE.fetch_add(n,Relaxed)+n,Relaxed);} p }
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size() as u64,Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,old:Layout,n:usize)->*mut u8 {let r=System.realloc(p,old,n); if !r.is_null(){let n=n as u64; ALLOC.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);LIVE.fetch_sub(old.size() as u64,Relaxed);PEAK.fetch_max(LIVE.fetch_add(n,Relaxed)+n,Relaxed);}r}
}
#[cfg(feature="counted")]
#[global_allocator] static A:Measured=Measured;
fn cpu_ns()->u64 {unsafe {let mut t=std::mem::zeroed();assert_eq!(libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut t),0); t.tv_sec as u64 * 1_000_000_000+t.tv_nsec as u64}}
fn rng(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn packet(scale:usize,style:usize)->Value {
 let blob=if style%3==0 {"\0\n🫧\"é".repeat(scale)}else{"a".repeat(scale)};
 let mut p=json!({"v":3,"tree":"owned-fixture","scope":"universal","branch":"fixture","head":"a".repeat(40),"catalog":"b".repeat(40),"repository_key":"fixture","observer_protocol":3,"checkpoint":"matching","coverage":{"known":true},"snapshot":"c".repeat(64),"task_selection":"selected","completeness":"declared_evidence_available","task_cursor":"cursor9","evidence_cursor":"cursor0","pending_ci":{"run":2},"declared":[{"source":blob}],"references":[{"source":blob}],"native_hook_arrivals":{"events":[{"kind":"test","at":255}]},"recent_events_newest_first":[{"event":blob}],"changed_inputs_since_declaration":["src/owned"],"related_evidence":[{"id":"fixture","status":"active"}],"last_observed_return":{"kind":"test"},"verified_evidence":["fixture"]});
 let included=(0..style%9+1).map(|id|json!({"id":format!("fixture-{id}"),"statement":blob,"source":"src/fixture.rs","tested_commit":"a".repeat(40),"commit":"b".repeat(40),"status":"active"})).collect::<Vec<_>>();
 p["task"]=json!({"id":"owned-fixture","version":1,"status":"active","objective":"test compact packet","criteria":"exact bytes","next":"compare independently","last_verified":"new fixture","pending":{"id":"owned","operation":"measure"},"unresolved":[{"id":"test","operation":blob}],"required_evidence":{"included":included,"unavailable":[]},"budget":null,"ci":null});
 match style%7 {0=>{},1=>{p["task"]=Value::Null;},2=>{p.as_object_mut().unwrap().remove("task");},3=>{p["task"]["required_evidence"]=Value::Null;},4=>{p["task"]["required_evidence"]["included"]=json!([{"id":"x"}]);},5=>{p["task"]["required_evidence"]["included"]=json!([false]);},6=>{p["task"]["unresolved"]=json!([false]);},_=>{}}p
}
fn apply(f:fn(&mut Value,usize), mut p:Value, limit:usize)->(bool,Value){(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut p,limit))).is_ok(),p)}
fn controls()->(usize,usize,usize){std::panic::set_hook(Box::new(|_|{}));let mut count=0;let mut panics=0;let mut predicate=0;let mut s=0x9fe0_a241_abcd_8611;
 // Check that compact Display and serialize size predicates compare the exact same threshold.
 let char_set=['\u{0}','\u{1}','\u{1f}','\n','\r','\t','\u{7f}','"','\\','🫧','é','\u{2028}','一','a','A'];
 for i in 0..4096{let mut blob=String::new();for _ in 0..(i%127){blob.push(char_set[(rng(&mut s)%char_set.len()as u64)as usize])}let value=json!({"text":blob,"numeric":[f64::from_bits(rng(&mut s)),0.0,-0.0,f64::INFINITY,u64::MAX as u128],"key\n🫧": [null,false,true]});let len=value.to_string().len();assert_eq!(len,serde_json::to_vec(&value).unwrap().len());for l in [0,len.saturating_sub(2),len-1,len,len+1,len+2,8192]{assert_eq!(after::packet_exceeds(&value,l),len>l);predicate+=1}}
 for style in 0..42 {for scale in [0,1,16,63,128,255,512,1024,4096] {let p=packet(scale,style);let l=p.to_string().len();for limit in [220,221,512,1024,2700,2730,2790,2950,4096,65536,l.saturating_add(159),l+160,l+161,l+219,l+220,l+221]{let a=apply(before::compact_packet,p.clone(),limit);let b=apply(after::compact_packet,p.clone(),limit);assert_eq!(a,b,"style={style} scale={scale} limit={limit}");assert_eq!(a.1.to_string(),b.1.to_string());count+=1;if !a.0{panics+=1}}}}
 // Fuzz nested fields and root types; the original panic/partial mutation is not changed.
 for _ in 0..2048{let scale=(rng(&mut s)%1024)as usize;let style=(rng(&mut s)%42)as usize;let mut p=packet(scale,style);let values=[Value::Null,json!(false),json!("bad"),json!([]),json!({}),json!(1),json!([null]),json!("\u{0}💫")];if rng(&mut s)%13==0{p=values[rng(&mut s)as usize%values.len()].clone()}else {let key=["task","details_omitted","declared","references","native_hook_arrivals","recent_events_newest_first","changed_inputs_since_declaration","related_evidence","pending_ci","last_observed_return","verified_evidence"][rng(&mut s)as usize%11];if rng(&mut s)%2==0{p[key]=values[rng(&mut s)as usize%values.len()].clone()}else{p.as_object_mut().unwrap().remove(key);}}let limit=220+(rng(&mut s)%4000)as usize;let a=apply(before::compact_packet,p.clone(),limit);let b=apply(after::compact_packet,p.clone(),limit);assert_eq!(a,b);assert_eq!(a.1.to_string(),b.1.to_string());count+=1;if !a.0{panics+=1}}
 (count,panics,predicate)}
#[derive(Default,Debug)]struct M{ns:u64,alloc:u64,bytes:u64,peak:u64}
type Fun=fn(&mut Value,usize);
fn measured(f:Fun,p:&Value,limit:usize,repeat:usize)->M{let mut m=M::default();for _ in 0..repeat{let mut q=p.clone();let start_live=LIVE.load(Relaxed);PEAK.store(start_live,Relaxed);ALLOC.store(0,Relaxed);BYTES.store(0,Relaxed);let t=cpu_ns();f(black_box(&mut q),black_box(limit));m.ns+=cpu_ns()-t;black_box(&q);m.peak=m.peak.max(PEAK.load(Relaxed)-start_live);m.alloc+=ALLOC.load(Relaxed);m.bytes+=BYTES.load(Relaxed);drop(q);}m.ns/=repeat as u64;m.alloc/=repeat as u64;m.bytes/=repeat as u64;m}
fn main(){let (pairs,panics,predicates)=controls();println!("exact_compaction_pairs={pairs} matching_panics={panics} exact_threshold_checks={predicates}");println!("case,input_bytes,output_bytes,round,arm,cpu_ns,alloc,bytes,peak");let scenarios=[("small",0,7),("near",64,7),("sparse",128,7),("medium",512,7),("large",4096,7),("huge",32768,7),("unicode",1024,0),("unicode_large",4096,0),("task_null",4096,1),("missing_task",4096,2),("empty_evidence",4096,4)];let f=[before::compact_packet as Fun,after::compact_packet as Fun];for(name,scale,style)in scenarios {let p=packet(scale,style);let input=p.to_string().len();let mut q=p.clone();f[0](&mut q,2950);let output=q.to_string().len();let repeat=if input>100000 {8}else{32};for _ in 0..2{for arm in f{black_box(measured(arm,&p,2950,repeat));}}for r in 0..17{for arm in if r%2==0{[0,1]}else{[1,0]}{let m=measured(f[arm],&p,2950,repeat);println!("{name},{input},{output},{r},{arm},{},{},{},{}",m.ns,m.alloc,m.bytes,m.peak)}}}}
