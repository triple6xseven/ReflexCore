mod before; mod after;
use std::alloc::{GlobalAlloc, Layout,System};
use std::sync::atomic::{AtomicU64,AtomicUsize,Ordering};
use std::time::Instant;
use std::hint::black_box;
struct Alloc;
static CALLS:AtomicU64=AtomicU64::new(0);
static LIVE:AtomicUsize=AtomicUsize::new(0);
static PEAK:AtomicUsize=AtomicUsize::new(0);
#[global_allocator] static A:Alloc=Alloc;
fn add(n:usize){let live=LIVE.fetch_add(n,Ordering::Relaxed)+n;PEAK.fetch_max(live,Ordering::Relaxed);}
unsafe impl GlobalAlloc for Alloc {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){CALLS.fetch_add(1,Ordering::Relaxed);add(l.size())}p}
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8 {let p=System.alloc_zeroed(l);if !p.is_null(){CALLS.fetch_add(1,Ordering::Relaxed);add(l.size())}p}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 {let q=System.realloc(p,l,n);if !q.is_null(){CALLS.fetch_add(1,Ordering::Relaxed);if n>=l.size(){add(n-l.size())}else{LIVE.fetch_sub(l.size()-n,Ordering::Relaxed);}}q}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Ordering::Relaxed);System.dealloc(p,l)}
}
fn payload(w:u32,h:u32,alpha:bool,seed:u64)->Vec<u8>{
    let mut x=seed;let n=w as usize*h as usize*(3+usize::from(alpha));(0..n).map(|_|{x^=x<<13;x^=x>>7;x^=x<<17;x as u8}).collect()
}
fn run(w:u32,h:u32,a:bool,b:&[u8],new:bool)->Option<Vec<f32>>{
    if new{after::Pixels::center_rgb(w,h,a,b).map(|p|p.0)}else{before::Pixels::center_rgb(w,h,a,b).map(|p|p.0)}
}
fn eq(a:&[f32],b:&[f32]){assert_eq!(a.len(),b.len());assert!(a.iter().zip(b).all(|(x,y)|x.to_bits()==y.to_bits()));}
fn case(w:u32,h:u32,a:bool,seed:u64){let b=payload(w,h,a,seed);let x=run(w,h,a,&b,false).unwrap();let y=run(w,h,a,&b,true).unwrap();eq(&x,&y)}
fn q(a:&mut [u128],x:usize)->u128{a.sort_unstable();a[(a.len()*x).div_ceil(100)-1]}
fn cpu_ns()->u128{
    let mut t=libc::timespec{tv_sec:0,tv_nsec:0};
    assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut t)},0);
    t.tv_sec as u128*1_000_000_000+t.tv_nsec as u128
}
fn main(){
    let mut cases=0;
    for (w,h) in [(1,1),(3,1),(1,3),(8192,1),(1,8192),(223,223),(224,224),(225,225),(227,643),(643,227),(1920,1080),(3840,2160),(2160,3840),(8192,1012),(1012,8192)]{
        for a in [false,true]{case(w,h,a,31);cases+=1;}
    }
    let mut seed=0x9be13dd0u64;
    for _ in 0..256{seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;let w=(seed%515+1)as u32;let h=(seed.rotate_left(21)%515+1)as u32;case(w,h,seed&1!=0,seed);cases+=1;}
    for (w,h,a) in [(0,1,false),(u32::MAX,u32::MAX,true),(8193,1,true),(3841,2160,false),(2,2,true)]{assert!(run(w,h,a,&[0;3],false).is_none()&&run(w,h,a,&[0;3],true).is_none());}
    // Degenerate alpha and channel bounds independently check expected white/red.
    let clear=run(1,1,true,&[255,0,0,0],true).unwrap();let white=run(1,1,false,&[255,255,255],true).unwrap();eq(&clear,&white);
    eprintln!("{} paired generated cases, 5 refusal controls, bitwise result parity",cases);
    println!("width,height,alpha,before_p50_ns,before_p95_ns,after_p50_ns,after_p95_ns,before_cpu_p50_ns,before_cpu_p95_ns,after_cpu_p50_ns,after_cpu_p95_ns,before_allocs,after_allocs,before_peak_heap_bytes,after_peak_heap_bytes");
    for (w,h) in [(1,1),(32,32),(96,64),(127,127),(200,200),(223,223),(224,224),(640,480),(1920,1080),(3840,2160)] {for a in [false,true]{
        let b=payload(w,h,a,0x535243);let expected=run(w,h,a,&b,false).unwrap();for _ in 0..3{eq(&expected,&run(w,h,a,&b,true).unwrap())}
        let mut times=[Vec::with_capacity(31),Vec::with_capacity(31)];let mut cpus=[Vec::with_capacity(31),Vec::with_capacity(31)];let mut mem=[(0,0);2];
        for i in 0..31{for arm in if i%2==0{[0,1]}else{[1,0]}{
            let live=LIVE.load(Ordering::Relaxed);PEAK.store(live,Ordering::Relaxed);CALLS.store(0,Ordering::Relaxed);
            let cp=cpu_ns();let start=Instant::now();let out=black_box(run(w,h,a,black_box(&b),arm==1)).unwrap();let elapsed=start.elapsed().as_nanos();let cpu=cpu_ns()-cp;
            mem[arm]=(CALLS.load(Ordering::Relaxed),PEAK.load(Ordering::Relaxed)-live);
            eq(&expected,&out);drop(out);times[arm].push(elapsed);cpus[arm].push(cpu);
        }}
        let m0=q(&mut times[0],50);let p0=q(&mut times[0],95);let m1=q(&mut times[1],50);let p1=q(&mut times[1],95);
        let c0=q(&mut cpus[0],50);let c95=q(&mut cpus[0],95);let c1=q(&mut cpus[1],50);let d95=q(&mut cpus[1],95);
        println!("{w},{h},{a},{m0},{p0},{m1},{p1},{c0},{c95},{c1},{d95},{},{},{},{}",mem[0].0,mem[1].0,mem[0].1,mem[1].1);
    }}
}
