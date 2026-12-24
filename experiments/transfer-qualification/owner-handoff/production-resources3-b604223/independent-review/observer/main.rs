#![allow(dead_code,non_snake_case)]
mod before; mod after; mod privacy; mod provider;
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
use provider::W;
fn make(i:usize,k:usize)->W {let title:Vec<u16>=if k==0 {format!("Generated fixture title {i}").encode_utf16().collect()}else {vec![0x61;k]};let len=title_len(&title); W{title,len,visible:true,cloaked:0,dwm_ok:true,text_ok:true,rect:Some([10,20,800,600]),pid:100+i as u32,stale:false}}
fn title_len(t:&Vec<u16>)->i32{t.len() as i32}
fn seeded(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn snapshots()->usize{let mut n=0;let mut s=0x9fe0_a241_abcd_8611;for i in 0..768 {
 let count=(seeded(&mut s)%31) as usize;let mut windows=Vec::new();for j in 0..count{let k=[0,1,2,127,128,129,130,255,4094,4095,4096,4097,8192][seeded(&mut s) as usize%13];let mut w=make(j,k);let kind=seeded(&mut s)%15;match kind {0=>w.visible=false,1=>w.cloaked=1,2=>{w.cloaked=1;w.dwm_ok=false},3=>w.len=-1,4=>w.len=0,5=>w.text_ok=false,6=>w.rect=None,7=>w.title.fill(0x20),8=>w.title.fill(0xd800),9=>w.title.fill(0xdc00),10=>{if !w.title.is_empty(){w.title[0]=0;let end=w.title.len()-1;w.title[end]=0xd800;}},11=>w.len=if w.len>1 {w.len/2}else {1},12=>w.len=i32::MAX,13=>w.stale=true,_=>{w.rect=Some([i32::MIN,i32::MAX,i32::MAX,i32::MIN]);w.pid=0;}}windows.push(w);}
 let ok=i%19!=0;provider::configure(windows,(i%(count+1)),ok,true);
 let get=|f:fn()->Result<Value,Box<dyn std::error::Error>>|{let rr=f().map(|mut v|{v.as_object_mut().unwrap().remove("timestamp_ms");v.as_object_mut().unwrap().remove("capture_us");v}).map_err(|e|e.to_string());let tr=provider::trace();provider::clear_trace();(rr,tr)};
 let b=get(before::capture_value);let a=get(after::capture_value);assert_eq!(a,b);n+=1;
 // Check both actual lookup functions and the ambiguous same-title ownership guard.
 let title="Generated fixture title 0";assert_eq!(before::find_window_handle(title,None),after::find_window_handle(title,None));provider::clear_trace(); assert_eq!(before::find_window_handle(title,Some(100)),after::find_window_handle(title,Some(100)));provider::clear_trace();assert_eq!(before::require_owned_window(title,"0x1",100).is_ok(),after::require_owned_window(title,"0x1",100).is_ok());provider::clear_trace();n+=3;
 if let Ok(mut report)=a.0 {privacy::sanitize_window_report(&mut report);assert!(report["windows"].as_array().unwrap().iter().all(|w|w["title"]=="[private]"));n+=1;}}
 // Specific title length boundaries and one exact provider capacity trace per sample.
 for k in [1,2,127,128,129,130,4095,4096,4097,8192] {let w=make(0,k);provider::configure(vec![w],1,true,true);let before=before::capture_value().unwrap();let tr=provider::trace();provider::clear_trace();let after=after::capture_value().unwrap();assert_eq!(before["windows"],after["windows"]);assert_eq!(tr,provider::trace());assert!(tr.contains(&(6,1,(k.min(4096)+1)as i32)));n+=1;}
 // Ambiguous same-title ownership denied despite same pid and valid handle.
 let mut w=make(0,0);let mut v=w.clone();v.pid=100;provider::configure(vec![w,v],1,true,true);let title="Generated fixture title 0";assert!(before::require_owned_window(title,"0x1",100).is_err());assert!(after::require_owned_window(title,"0x1",100).is_err());n+=2;n}
#[derive(Default, Debug)]struct M{ns:u64,alloc:u64,bytes:u64,peak:u64}
type Fun=fn()->Result<Value,Box<dyn std::error::Error>>;
fn measured(f:Fun,repeat:usize)->M{let start_live=LIVE.load(Relaxed);PEAK.store(start_live,Relaxed);ALLOC.store(0,Relaxed);BYTES.store(0,Relaxed);let t=cpu_ns();for _ in 0..repeat {let v=black_box(f().unwrap());drop(black_box(v));}let elapsed=cpu_ns()-t;let peak=PEAK.load(Relaxed)-start_live;let alloc=ALLOC.load(Relaxed)/repeat as u64;let bytes=BYTES.load(Relaxed)/repeat as u64;assert_eq!(start_live,LIVE.load(Relaxed));M{ns:elapsed/repeat as u64,alloc,bytes,peak}}
fn main(){println!("matched_control_comparisons={}",snapshots());println!("n,title,style,round,arm,cpu_ns,alloc,bytes,peak");let scenarios=[(1,0,"ordinary"),(8,0,"ordinary"),(32,0,"ordinary"),(64,0,"ordinary"),(256,0,"ordinary"),(64,1,"ordinary"),(64,128,"ordinary"),(64,129,"ordinary"),(64,4096,"ordinary"),(64,0,"mixed"),(64,0,"invalid"),(64,0,"first_long"),(64,0,"hidden")];let funcs=[before::capture_value as Fun,after::capture_value as Fun];for(n,k,style)in scenarios {let mut ws=(0..n).map(|i|make(i,k)).collect::<Vec<_>>(); match style{"mixed"=>{for(i,w)in ws.iter_mut().enumerate(){if i%3==0{*w=make(i,4096)}else if i%7==0 {w.rect=None}}},"invalid"=>{for w in &mut ws{w.text_ok=false}},"first_long"=>ws[0]=make(0,4096),"hidden"=>{for w in &mut ws {w.visible=false}},_=>{}}provider::configure(ws,1,true,false);let repeat=(4096/n).clamp(8,512);for _ in 0..2 {for f in funcs{black_box(measured(f,repeat));}}for r in 0..9{for arm in if r%2==0{[0,1]}else{[1,0]}{let m=measured(funcs[arm],repeat);println!("{n},{k},{style},{r},{arm},{},{},{},{}",m.ns,m.alloc,m.bytes,m.peak)}}}}
