#![allow(dead_code)]
use serde::{Serialize,de::DeserializeOwned};
use serde_json::{json,Value};
use std::{alloc::{GlobalAlloc, Layout,System},sync::atomic::{AtomicUsize,Ordering::Relaxed},time::Instant,
 io::{self,Read,Write}};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
const LIMIT:usize=262144;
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
#[path="before.rs"]mod before;
#[path="after.rs"]mod after;
mod wire;
trait Endpoint:Default{
 fn send<T:Serialize>(&mut self,out:&mut impl Write,v:&T)->Result<()>;
 fn recv<T:DeserializeOwned>(&mut self,input:&mut impl Read)->Result<T>;
 fn capacity(&self)->usize;
}
macro_rules! endpoint {($t:ty)=>{impl Endpoint for $t{
 fn send<T:Serialize>(&mut self,out:&mut impl Write,v:&T)->Result<()>{self.send(out,v)}
 fn recv<T:DeserializeOwned>(&mut self,input:&mut impl Read)->Result<T>{self.recv(input)}
 fn capacity(&self)->usize{self.capacity()}
}}}
endpoint!(before::Scratch);endpoint!(after::Scratch);
fn header(n:usize)->Value{json!({"version":1,"session":"ab".repeat(28),"run":"cd".repeat(28),"action":n,"hwnd":9,"pid":42,"deadline_us":12345,"capability":"assert-value"})}
fn request(n:usize,len:usize)->wire::Request{serde_json::from_value(json!({"header":header(n),"payload":{
 "action":"assert-value","name":"Owned Input","automation_id":null,"path":null,"kind":null,"value":"P".repeat(len),"execute":false,
 "timeout_ms":500,"max_nodes":0,"fixture_owner":42,"require_foreground":false}})).unwrap()}
fn reply(n:usize,len:usize)->wire::Reply{serde_json::from_value(json!({"header":header(n),"result":{"Ok":{
 "schema":"reflexcore.uia.action.v1","status":"assertion_passed","verification":"verified",
 "phases":{"entry_us":10,"com_us":1,"uia_us":2,"discovery_us":3,"operation_us":4,"publishing_us":5},
 "matches":[{"name":"[private]","automation_id":"[private]","type":"Edit","path":"0/1","description_fixture":"x".repeat(len)}]
 }}})).unwrap()}
fn errors<T:Serialize>(v:&T){
 let mut a=before::Scratch::default();let mut b=after::Scratch::default();
 let(mut x,mut y)=(Vec::new(),Vec::new());
 let r=a.send(&mut x,v).err().map(|e|e.to_string());let s=b.send(&mut y,v).err().map(|e|e.to_string());
 assert_eq!(r,s);assert_eq!(x,y);
}
fn controls(){
 let (mut a,mut b)=(before::Scratch::default(),after::Scratch::default());let mut checks=0;
 for v in [Value::Null,json!(""),json!({"p":"X".repeat(300)}),json!({"p":"😀\u{0000}\""}),
    json!("X".repeat(LIMIT-2)),json!("X".repeat(LIMIT-1)),json!("X".repeat(LIMIT*4))]{
   errors(&v);checks+=1;
 }
 // Consecutive valid/invalid input and exact boundary with no trailing contamination.
 let cases=vec![vec![],vec![0,0,0,0],((LIMIT+1)as u32).to_le_bytes().to_vec(),
 vec![8,0,0,0,b'{'],vec![2,0,0,0,b'{',b'}'],vec![1,0,0,0,b'x'],vec![2,0,0,0,b'{',b'{'],
 vec![3,0,0,0,b'1',b' ',b' '],vec![3,0,0,0,b'1',b' ',b'2']];
 for data in cases{
   let(mut x,mut y)=(data.as_slice(),data.as_slice());
   let l=a.recv::<Value>(&mut x).map_err(|e|e.to_string());
   let r=b.recv::<Value>(&mut y).map_err(|e|e.to_string());
   assert_eq!(l,r);assert_eq!(x,y);
   assert!(b.capacity()<=64*1024);checks+=1;
 }
 for i in 1..=32{
    let req=request(i,i*5);let rep=reply(i,i*3);
    let mut x=Vec::new();let mut y=Vec::new();
    a.send(&mut x,&req).unwrap();b.send(&mut y,&req).unwrap();assert_eq!(x,y);
    a.send(&mut x,&rep).unwrap();b.send(&mut y,&rep).unwrap();assert_eq!(x,y);
    let(mut xx,mut yy)=(x.as_slice(),y.as_slice());
    let l=a.recv::<wire::Request>(&mut xx).unwrap();let r=b.recv::<wire::Request>(&mut yy).unwrap();
    assert!(wire::allowed(&l)&&wire::allowed(&r));
    let ll=a.recv::<wire::Reply>(&mut xx).unwrap();let rr=b.recv::<wire::Reply>(&mut yy).unwrap();
    assert!(wire::header_match(&l,&ll)&&wire::header_match(&r,&rr));assert!(xx.is_empty()&&yy.is_empty());
    assert_eq!(serde_json::to_value(l).unwrap(),serde_json::to_value(r).unwrap());
    assert_eq!(serde_json::to_value(ll).unwrap(),serde_json::to_value(rr).unwrap());checks+=1;
 }
 // Existing type / header / semantic gates still reject stale or untrusted frames.
 let req=request(5,16);let wrong=reply(6,16);let right=reply(5,16);assert!(!wire::header_match(&req,&wrong));assert!(wire::header_match(&req,&right));
 assert!(!wire::valid_result(&json!({"status":"issued","verification":"verified"}),"invoke"));
 assert!(!wire::valid_phases(&json!({"discovery_us":"private"})));
 for field in ["foreign","payload"]{let mut v=serde_json::to_value(&req).unwrap();v[field]=json!("bad");let mut x=Vec::new();let mut y=Vec::new();a.send(&mut x,&v).unwrap();b.send(&mut y,&v).unwrap();assert!(a.recv::<wire::Request>(&mut x.as_slice()).is_err());assert!(b.recv::<wire::Request>(&mut y.as_slice()).is_err());checks+=1;}
 // Actual read/write with short and interrupted IO, plus real write-error lengths.
 struct Short<'a>{bytes:&'a[u8],interrupted:bool,step:usize}
 impl Read for Short<'_>{fn read(&mut self,out:&mut[u8])->io::Result<usize>{
   if !self.interrupted{self.interrupted=true;return Err(io::ErrorKind::Interrupted.into())}
   let n=self.bytes.len().min(out.len()).min(self.step);out[..n].copy_from_slice(&self.bytes[..n]);self.bytes=&self.bytes[n..];Ok(n)
 }}
 struct Writer{bytes:Vec<u8>,interrupted:bool,step:usize,fail:Option<usize>,flush_fail:bool}
 impl Write for Writer{
   fn write(&mut self,buf:&[u8])->io::Result<usize>{
    if !self.interrupted{self.interrupted=true;return Err(io::ErrorKind::Interrupted.into())}
    if self.fail.is_some_and(|x|self.bytes.len()>=x){return Err(io::ErrorKind::BrokenPipe.into())}
    let mut n=buf.len().min(self.step);if let Some(max)=self.fail{n=n.min(max-self.bytes.len());}self.bytes.extend_from_slice(&buf[..n]);Ok(n)
   }
   fn flush(&mut self)->io::Result<()>{if self.flush_fail{Err(io::ErrorKind::BrokenPipe.into())}else{Ok(())}}
 }
 for step in [1,3,1024]{for fail in [None,Some(0),Some(2),Some(9)]{for flush_fail in [false,true]{
   let mut x=Writer{bytes:Vec::new(),interrupted:false,step,fail,flush_fail};let mut y=Writer{bytes:Vec::new(),interrupted:false,step,fail,flush_fail};
   let v=json!({"field":"test😀"});
   let l=a.send(&mut x,&v).map_err(|e|e.to_string());let r=b.send(&mut y,&v).map_err(|e|e.to_string());assert_eq!(l,r);assert_eq!(x.bytes,y.bytes);
   let mut xx=Short{bytes:&x.bytes,interrupted:false,step};let mut yy=Short{bytes:&y.bytes,interrupted:false,step};
   assert_eq!(a.recv::<Value>(&mut xx).map_err(|e|e.to_string()),b.recv::<Value>(&mut yy).map_err(|e|e.to_string()));checks+=1;
 }}}
 let mut x=Vec::new();let large=json!("x".repeat(LIMIT-2));a.send(&mut x,&large).unwrap();let mut y=Vec::new();b.send(&mut y,&large).unwrap();assert_eq!(x,y);assert_eq!(b.capacity(),0);
 assert_eq!(a.recv::<Value>(&mut x.as_slice()).unwrap(),b.recv::<Value>(&mut y.as_slice()).unwrap());assert_eq!(b.capacity(),0);checks+=1;
 println!("# {checks} exact wire/error/typed/negative controls and existing header/result gates");
}
#[repr(C)]struct Timespec{sec:std::ffi::c_long,nsec:std::ffi::c_long}
unsafe extern "C"{fn clock_gettime(clock:std::ffi::c_int,ts:*mut Timespec)->std::ffi::c_int;}
fn cpu_ns()->u64{let mut v=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut v)},0);v.sec as u64*1_000_000_000+v.nsec as u64}
struct Pipe {
 stream:std::os::unix::net::UnixStream,
 writes:usize,
}
impl Read for Pipe{fn read(&mut self,buf:&mut[u8])->io::Result<usize>{self.stream.read(buf)}}
impl Write for Pipe{
 fn write(&mut self,buf:&[u8])->io::Result<usize>{self.writes+=1;self.stream.write(buf)}
 fn flush(&mut self)->io::Result<()>{self.stream.flush()}
}
fn session<E:Endpoint+Send>(req:&wire::Request,rep:&wire::Reply,n:usize)->[u64;6]{
 let(a,b)=std::os::unix::net::UnixStream::pair().unwrap();
 let mut parent=Pipe{stream:a,writes:0};let mut worker=Pipe{stream:b,writes:0};
 let ready=std::sync::Barrier::new(2);let done=std::sync::Barrier::new(2);let release=std::sync::Barrier::new(2);
 std::thread::scope(|s|{
  let t=s.spawn(||{
   let mut scratch=E::default();ready.wait();
   for _ in 0..n{let q=scratch.recv::<wire::Request>(&mut worker).unwrap();std::hint::black_box(q);scratch.send(&mut worker,rep).unwrap();}
   done.wait();release.wait();worker.writes
  });
  let mut scratch=E::default();ready.wait();
  let(c,b,l)=(CALLS.load(Relaxed),BYTES.load(Relaxed),LIVE.load(Relaxed));PEAK.store(l,Relaxed);let cpu=cpu_ns();let now=Instant::now();
  for _ in 0..n{scratch.send(&mut parent,req).unwrap();let r=scratch.recv::<wire::Reply>(&mut parent).unwrap();std::hint::black_box(r);}
  done.wait();
  let mut stats=[now.elapsed().as_nanos()as u64,cpu_ns()-cpu,(CALLS.load(Relaxed)-c)as u64,(BYTES.load(Relaxed)-b)as u64,PEAK.load(Relaxed).saturating_sub(l)as u64,0];
  release.wait();stats[5]=(parent.writes+t.join().unwrap())as u64;stats
 })
}
fn bench(){
 println!("count,payload_units,old_elapsed_p50_ns,new_elapsed_p50_ns,old_elapsed_p95_ns,new_elapsed_p95_ns,old_cpu_p50_ns,new_cpu_p50_ns,old_cpu_p95_ns,new_cpu_p95_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes,old_peak_additional_live_heap,new_peak_additional_live_heap,old_write_syscalls,new_write_syscalls");
 for(n,len)in [(1,64),(32,64),(512,64),(128,4096),(32,60000),(32,200000)]{
   let req=request(1,len);let rep=reply(1,len);
   let(mut a,mut b)=(Vec::new(),Vec::new());
   for i in 0..33{
    let (x,y)=if i%2==0{(session::<before::Scratch>(&req,&rep,n),session::<after::Scratch>(&req,&rep,n))}
    else{let y=session::<after::Scratch>(&req,&rep,n);(session::<before::Scratch>(&req,&rep,n),y)};
    a.push(x);b.push(y);
   }
   print!("{n},{len}");
   for k in 0..6{a.sort_by_key(|r|r[k]);b.sort_by_key(|r|r[k]);print!(",{},{}",a[16][k],b[16][k]);if k<2{print!(",{},{}",a[31][k],b[31][k]);}}
   println!();
 }
}
fn main(){controls();bench();}
