#![allow(dead_code)]
use std::{alloc::{GlobalAlloc, Layout,System},sync::atomic::{AtomicUsize,Ordering::Relaxed},time::Instant};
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
mod rvf1;
#[path="before.rs"]mod before;
#[path="after.rs"]mod after;
type Scale=fn(&[u8],usize,usize,usize,&mut[u8],usize,usize);
fn source(sw:usize,sh:usize,stride:usize)->Vec<u8>{
 let mut src=vec![0xBC;stride*sh];
 for y in 0..sh{for x in 0..sw{
   let off=y*stride+x*4;
   src[off..off+4].copy_from_slice(&((x as u32).wrapping_mul(0x9E3779B9)^(y as u32).wrapping_mul(0x7F4A7C15)).to_le_bytes());
 }}
 src
}
fn compare(src:&[u8],stride:usize,sw:usize,sh:usize,dw:usize,dh:usize,extra:usize){
 let mut a=vec![0xCD;dw*dh*4+extra];let mut b=a.clone();
 before::scale(src,stride,sw,sh,&mut a,dw,dh);after::scale(src,stride,sw,sh,&mut b,dw,dh);
 assert_eq!(a,b,"{sw}x{sh}->{dw}x{dh}, stride={stride}");
 assert!(a[dw*dh*4..].iter().all(|&x|x==0xCD));
 for &(x,y) in &[(0,0),(dw-1,dh-1),(dw/2,dh/2)]{
   let at=(y*dw+x)*4;let from=(y*sh/dh)*stride+(x*sw/dw)*4;
   assert_eq!(&b[at..at+4],&src[from..from+4]);
 }
}
fn controls(){
 let mut checks=0;
 for sw in 1..=31{for sh in 1..=13 {
  for pad in [0,3,17]{
   let stride=sw*4+pad;let src=source(sw,sh,stride);
   for dw in 1..=sw+3{for dh in 1..=sh+2 {compare(&src,stride,sw,sh,dw,dh,5);checks+=1;}}
  }
 }}
 // Independently verify packet header+payload bytes compare and invalid packets
 // remain rejected before any bytes are written.
 use rvf1::{Header,Signal};
 let src=source(7,5,32);let mut a=vec![0;4*3*4];let mut b=a.clone();
 before::scale(&src,32,7,5,&mut a,4,3);after::scale(&src,32,7,5,&mut b,4,3);
 let h=Header{status:Signal::Live,width:4,height:3,generation:1,sequence:2,captured:3};
 let(mut x,mut y)=(Vec::new(),Vec::new());before::encode(&mut x,h,&a).unwrap();after::encode(&mut y,h,&b).unwrap();assert_eq!(x,y);checks+=1;
 for bad in [Header{generation:0,..h},Header{sequence:0,..h},Header{captured:0,..h},Header{width:1281,..h},
 Header{status:Signal::Heartbeat,..h}]{
   let(mut x,mut y)=(Vec::new(),Vec::new());assert!(before::encode(&mut x,bad,&a).is_err());assert!(after::encode(&mut y,bad,&b).is_err());assert!(x.is_empty()&&y.is_empty());checks+=1;
 }
 let (mut x,mut y)=(Vec::new(),Vec::new());assert!(before::encode(&mut x,h,&a[..a.len()-1]).is_err());assert!(after::encode(&mut y,h,&b[..b.len()-1]).is_err());assert!(x.is_empty()&&y.is_empty());checks+=1;
 println!("# {checks} exact BGRA and packet/negative cases");
}
#[repr(C)]struct Timespec{sec:std::ffi::c_long,nsec:std::ffi::c_long}
unsafe extern "C"{fn clock_gettime(clock:std::ffi::c_int,ts:*mut Timespec)->std::ffi::c_int;}
fn cpu_ns()->u64{let mut v=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut v)},0);v.sec as u64*1_000_000_000+v.nsec as u64}
fn measure(f:Scale,src:&[u8],stride:usize,sw:usize,sh:usize,dst:&mut[u8],dw:usize,dh:usize)->[u64;5]{
 let(c,b,l)=(CALLS.load(Relaxed),BYTES.load(Relaxed),LIVE.load(Relaxed));PEAK.store(l,Relaxed);let cpu=cpu_ns();let now=Instant::now();
 f(std::hint::black_box(src),stride,sw,sh,std::hint::black_box(dst),dw,dh);
 let stats=[now.elapsed().as_nanos()as u64,cpu_ns()-cpu,(CALLS.load(Relaxed)-c)as u64,(BYTES.load(Relaxed)-b)as u64,PEAK.load(Relaxed).saturating_sub(l)as u64];assert_eq!(LIVE.load(Relaxed),l);stats
}
fn main(){
 controls();
 println!("sw,sh,dw,dh,stride,old_elapsed_p50_ns,new_elapsed_p50_ns,old_elapsed_p95_ns,new_elapsed_p95_ns,old_cpu_p50_ns,new_cpu_p50_ns,old_cpu_p95_ns,new_cpu_p95_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes,old_peak_additional_live_heap,new_peak_additional_live_heap");
 for(sw,sh,dw,dh,pad)in[(160,120,160,120,0),(1280,720,1280,720,64),(1920,1080,1280,720,0),
 (1920,1080,640,360,0),(3840,2160,1280,720,64),(1365,767,800,449,12),(4096,2160,1280,675,64)]{
   let stride=sw*4+pad;let src=source(sw,sh,stride);
   compare(&src,stride,sw,sh,dw,dh,0);
   let(mut a,mut b)=(Vec::new(),Vec::new());let mut da=vec![0;dw*dh*4];let mut db=da.clone();
   for i in 0..65 {
     let(x,y)=if i%2==0{(measure(before::scale,&src,stride,sw,sh,&mut da,dw,dh),measure(after::scale,&src,stride,sw,sh,&mut db,dw,dh))}
     else{let y=measure(after::scale,&src,stride,sw,sh,&mut db,dw,dh);(measure(before::scale,&src,stride,sw,sh,&mut da,dw,dh),y)};
     assert_eq!(da,db);assert_eq!(&x[2..],&[0,0,0]);assert_eq!(&y[2..],&[0,0,0]);
     a.push(x);b.push(y);
   }
   print!("{sw},{sh},{dw},{dh},{stride}");
   for k in 0..5{a.sort_by_key(|r|r[k]);b.sort_by_key(|r|r[k]);print!(",{},{}",a[32][k],b[32][k]);if k<2{print!(",{},{}",a[61][k],b[61][k]);}}
   println!();
 }
}
