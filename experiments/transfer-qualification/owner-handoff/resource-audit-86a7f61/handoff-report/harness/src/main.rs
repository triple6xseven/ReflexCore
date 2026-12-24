use std::{alloc::{GlobalAlloc, Layout,System}, sync::atomic::{AtomicUsize, Ordering::Relaxed}, time::Instant, fs::{self, File}, path::{Path, PathBuf}, io::{self, Read}};
struct Count;
static CALLS:AtomicUsize=AtomicUsize::new(0);
static REQUESTED:AtomicUsize=AtomicUsize::new(0);
static LIVE:AtomicUsize=AtomicUsize::new(0);
static PEAK:AtomicUsize=AtomicUsize::new(0);
fn increase(n:usize){let live=LIVE.fetch_add(n,Relaxed)+n;PEAK.fetch_max(live,Relaxed);}
unsafe impl GlobalAlloc for Count{
 unsafe fn alloc(&self,l:Layout)->*mut u8{
   let p=System.alloc(l);if !p.is_null(){CALLS.fetch_add(1,Relaxed);REQUESTED.fetch_add(l.size(),Relaxed);increase(l.size());}p
 }
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{
   let q=System.realloc(p,l,n);
   if !q.is_null(){CALLS.fetch_add(1,Relaxed);REQUESTED.fetch_add(n,Relaxed);
   if n>l.size(){increase(n-l.size())}else{LIVE.fetch_sub(l.size()-n,Relaxed);}}
   q
 }
}
#[global_allocator] static ALLOC:Count=Count;
#[derive(Debug,PartialEq,Eq)] enum Fault{VerificationFailed}
type Result<T>=std::result::Result<T,Fault>;
mod scope {
 use std::{io,fs::File,path::Path,os::unix::fs::MetadataExt};
 #[derive(Debug,PartialEq,Eq)]pub(super) struct FileIdentity(u64,u64);
 pub(super) fn open(p:&Path,read:bool,share:u32)->io::Result<File>{
     assert_eq!((read,share),(true,7));File::open(p)
 }
 pub(super) fn file_identity(f:&File)->io::Result<FileIdentity>{let m=f.metadata()?;Ok(FileIdentity(m.dev(),m.ino()))}
}
#[path="before.rs"]mod before;
#[path="after.rs"]mod after;
const MAX:usize=4*1024*1024;
type Verify=fn(&Path,&scope::FileIdentity,&[u8])->Result<()>;
fn paired(path:&Path,id:&scope::FileIdentity,expected:&[u8],want:bool){
 let a=before::check(path,id,expected);let b=after::check(path,id,expected);
 assert_eq!(a,b);assert_eq!(a.is_ok(),want);
}
struct Script<'a>{bytes:&'a[u8],step:usize,interrupt:bool,fail_at:Option<usize>,pos:usize,interrupted:bool}
impl Read for Script<'_>{
 fn read(&mut self,out:&mut[u8])->io::Result<usize>{
    if self.interrupt && !self.interrupted{self.interrupted=true;return Err(io::ErrorKind::Interrupted.into())}
    if self.fail_at.is_some_and(|at|self.pos>=at){return Err(io::ErrorKind::Other.into())}
    let mut n=out.len().min(self.step).min(self.bytes.len()-self.pos);
    if let Some(at)=self.fail_at{n=n.min(at-self.pos)}
    out[..n].copy_from_slice(&self.bytes[self.pos..self.pos+n]);self.pos+=n;Ok(n)
 }
}
fn script<'a>(bytes:&'a[u8],step:usize,interrupt:bool,fail_at:Option<usize>)->Script<'a>{
 Script{bytes,step,interrupt,fail_at,pos:0,interrupted:false}
}
// Exact bounded old comparison, modeled on generic Reader instead of Windows File.
fn old_stream(reader:impl Read,expected:&[u8])->bool{
 let mut b=Vec::new();
 reader.take(MAX as u64+1).read_to_end(&mut b).is_ok() && b.len()<=MAX && b==expected
}
fn controls(dir:&Path) {
 let file=dir.join("report");let foreign=dir.join("foreign");
 let mut ncases=0;
 for size in [0,1,7,65535,65536,65537,131072,MAX-1,MAX,MAX+1] {
   let data=(0..size).map(|i|(i%251)as u8).collect::<Vec<_>>();
   fs::write(&file,&data).unwrap();fs::write(&foreign,&data).unwrap();
   let id=scope::file_identity(&File::open(&file).unwrap()).unwrap();
   paired(&file,&id,&data,size<=MAX);ncases+=1;
   paired(&foreign,&id,&data,false);ncases+=1;
   if size>0 {
       let mut bad=data.clone();bad[0]^=1;paired(&file,&id,&bad,false);ncases+=1;
       bad[0]^=1;bad[size-1]^=1;paired(&file,&id,&bad,false);ncases+=1;
       paired(&file,&id,&data[..size-1],false);ncases+=1;
       if size<=MAX {let mut excess=data.clone();excess.push(42);paired(&file,&id,&excess,false);ncases+=1;}
   }
   for step in [1,17,4096,65536,131072] {
     if size>131072 && step==1{continue}
     for interrupt in [false,true]{
       for fail_at in [None,Some(0),Some(size/2),Some(size)]{
          let a=old_stream(script(&data,step,interrupt,fail_at),&data);
          let b=after::stream(script(&data,step,interrupt,fail_at),&data).unwrap_or(false);
          assert_eq!(a,b,"size={size},step={step},interrupt={interrupt},fail={fail_at:?}");ncases+=1;
       }
     }
   }
 }
 // Exact same object at a different name after a real owned rename.
 let stage=dir.join("staged.json");let published=dir.join("published.json");
 let original=b"{\"synthetic\":true}";
 fs::write(&stage,original).unwrap();
 let stage_pin=File::open(&stage).unwrap();
 let stage_id=scope::file_identity(&stage_pin).unwrap();
 paired(&stage,&stage_id,original,true);ncases+=1;
 fs::rename(&stage,&published).unwrap();
 paired(&published,&stage_id,original,true);ncases+=1;
 fs::write(&published,b"corrupt").unwrap();
 paired(&published,&stage_id,original,false);ncases+=1;
 fs::write(&published,original).unwrap();
 paired(&published,&stage_id,original,true);ncases+=1;
 fs::write(&stage,original).unwrap();fs::rename(&stage,&published).unwrap();
 paired(&published,&stage_id,original,false);ncases+=1;
 drop(stage_pin);
 // Empty expected but extra data, zero-length file with wrong identity, missing path.
 fs::write(&file,[0]).unwrap();let id=scope::file_identity(&File::open(&file).unwrap()).unwrap();
 paired(&file,&id,&[],false);ncases+=1;
 paired(&dir.join("missing"),&id,&[],false);ncases+=1;
 println!("# {ncases} matched accept/refuse controls (actual file identity + abstract short/interrupted/error reads)");
}
// Linux host process CPU clock; no Windows CPU claim.
#[repr(C)]
struct Timespec { sec: std::ffi::c_long, nsec: std::ffi::c_long }
unsafe extern "C" { fn clock_gettime(clock:std::ffi::c_int, ts:*mut Timespec)->std::ffi::c_int; }
fn process_cpu_ns()->u64{
 let mut value=Timespec{sec:0,nsec:0};
 assert_eq!(unsafe{clock_gettime(2,&mut value)},0);
 value.sec as u64*1_000_000_000+value.nsec as u64
}
fn measure(f:Verify,path:&Path,id:&scope::FileIdentity,expected:&[u8])->[u64;5]{
 let (calls,requested,live)=(CALLS.load(Relaxed),REQUESTED.load(Relaxed),LIVE.load(Relaxed));
 PEAK.store(live,Relaxed);let cpu=process_cpu_ns();let t=Instant::now();
 // Compare twice and reopen both times, as the normal stage and published checks do.
 // Rename and file replacement controls are separate; benchmark excludes publication.
 for _ in 0..2{assert!(std::hint::black_box(f(path,id,expected)).is_ok())}
 let result=[t.elapsed().as_nanos() as u64,(CALLS.load(Relaxed)-calls) as u64,
  (REQUESTED.load(Relaxed)-requested) as u64,(PEAK.load(Relaxed)-live) as u64,process_cpu_ns()-cpu];
 assert_eq!(LIVE.load(Relaxed),live);
 result
}
fn main(){
 let dir=PathBuf::from(std::env::args_os().nth(1).expect("owned scratch dir"));
 controls(&dir);
 let file=dir.join("bench-report");
 println!("bytes,old_median_ns,new_median_ns,old_allocations,new_allocations,old_cumulative_requested_bytes,new_cumulative_requested_bytes,old_peak_additional_live_heap,new_peak_additional_live_heap,old_process_cpu_ns,new_process_cpu_ns");
 for size in [64,256,4096,65536,524288,700123,MAX-51,MAX]{
   let data=(0..size).map(|i|(i%251)as u8).collect::<Vec<_>>();
   fs::write(&file,&data).unwrap();let id=scope::file_identity(&File::open(&file).unwrap()).unwrap();
   paired(&file,&id,&data,true);
   let (mut a,mut b)=(Vec::new(),Vec::new());
   for i in 0..65 {
     let (x,y)=if i%2==0{(measure(before::check,&file,&id,&data),measure(after::check,&file,&id,&data))}
       else{let y=measure(after::check,&file,&id,&data);(measure(before::check,&file,&id,&data),y)};
     a.push(x);b.push(y);
   }
   assert!(a.iter().all(|v|v[3]>=size as u64));assert!(b.iter().all(|v|v[3]==0));
   print!("{size}");
   for k in 0..5{a.sort_by_key(|r|r[k]);b.sort_by_key(|r|r[k]);print!(",{},{}",a[32][k],b[32][k]);}
   println!();
 }
}
