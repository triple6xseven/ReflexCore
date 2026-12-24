#![allow(dead_code)]
// The actual before/after photo modules are copied without changes. Only the
// native host headroom, unmeasured URL/Png entry point, and Windows-specific
// parent/identity bind are harness stubs. The exact local_files digest witness
// runs against freshly opened, separately confirmed owned regular files.
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::{self, File, OpenOptions};
use std::hint::black_box;
use std::io::{BufRead, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool,AtomicUsize,Ordering};
use std::time::Instant;
use tokio::sync::watch;
use sha2::{Digest,Sha256};
use serde_json::{json,Value};

const BYTE_LIMIT:u64=8*1024*1024;
const PIXEL_LIMIT:u32=3840*2160;
const LEGACY_PIXELS:u32=8_000_000;
const CANCEL:&str="Download cancelled.";
const INVALID:&str="Choose a static PNG, JPEG or WebP up to 8 MiB, 8,294,400 pixels (4K UHD) and 8,192 per side.";
const TARGET:&str="Choose an accessible local folder and keep the original image format.";
const WRITE:&str="The temporary image could not be saved or verified.";
type Checked<T>=Result<T,&'static str>;
struct Url;
mod neural_runtime {
    pub struct Room {pub available:usize,pub commit:usize}
    pub fn local_resource_headroom()->Result<Room,()> { Ok(Room{available:usize::MAX,commit:usize::MAX}) }
}
fn active(stop: &watch::Receiver<()>) -> Checked<()> {
    if stop.has_changed().unwrap_or(true) { Err(CANCEL) } else { Ok(()) }
}
fn check_png(_src:impl BufRead+Seek,_w:u32,_h:u32,_stop:&watch::Receiver<()>)->Checked<()> {
    unreachable!("PNG outside this WebP fixture")
}
mod hash_witness;
macro_rules! arm {
    ($name:ident) => {
        mod $name {
            use super::*;
            struct Request {url:String,output:PathBuf,width:u32,height:u32}
            mod photo;
            fn source(_s:&str)->Checked<(Url,photo::Format)> { unreachable!("no URL") }
            pub(super) fn check(file:File,w:u32,h:u32,stop:&watch::Receiver<()>)->Checked<()> {
                Request{url:String::new(),output:PathBuf::from("fixture.webp"),width:w,height:h}.check_image(file,stop)
            }
        }
    }
}
arm!(old);
arm!(new);

struct Counter;
static ACTIVE:AtomicBool=AtomicBool::new(false);
static LIVE:AtomicUsize=AtomicUsize::new(0);
static PEAK:AtomicUsize=AtomicUsize::new(0);
static CALLS:AtomicUsize=AtomicUsize::new(0);
static REQUESTED:AtomicUsize=AtomicUsize::new(0);
fn observed(add:usize,old:usize) {
    let now=if add>=old {LIVE.fetch_add(add-old,Ordering::Relaxed)+(add-old)}
            else {LIVE.fetch_sub(old-add,Ordering::Relaxed)-(old-add)};
    if ACTIVE.load(Ordering::Relaxed) {
        PEAK.fetch_max(now,Ordering::Relaxed);
        CALLS.fetch_add(1,Ordering::Relaxed);
        REQUESTED.fetch_add(add,Ordering::Relaxed);
    }
}
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){observed(l.size(),0)} p}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout) {LIVE.fetch_sub(l.size(),Ordering::Relaxed);System.dealloc(p,l)}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 {let q=System.realloc(p,l,n);if !q.is_null(){observed(n,l.size())} q}
}
#[global_allocator] static ALLOC:Counter=Counter;
fn measure_alloc(f:impl FnOnce())->Value {
    let start=LIVE.load(Ordering::Relaxed);
    PEAK.store(start,Ordering::Relaxed);CALLS.store(0,Ordering::Relaxed);REQUESTED.store(0,Ordering::Relaxed);
    ACTIVE.store(true,Ordering::Relaxed);f();ACTIVE.store(false,Ordering::Relaxed);
    json!({"calls":CALLS.load(Ordering::Relaxed),"requested_bytes":REQUESTED.load(Ordering::Relaxed),
           "peak_extra_live_bytes":PEAK.load(Ordering::Relaxed).saturating_sub(start)})
}
fn webp(w:u32,h:u32,random:bool)->Vec<u8> {
    let mut pixels=vec![0;(w*h*3) as usize];
    let mut x=0x9322d1f6u64;
    for (i,p) in pixels.iter_mut().enumerate() {
        x^=x<<13;x^=x>>7;x^=x<<17;
        *p=if random {x as u8} else {(i%13) as u8*8};
    }
    let mut out=vec![];
    image_webp::WebPEncoder::new(&mut out).encode(&pixels,w,h,image_webp::ColorType::Rgb8).unwrap();
    out
}
fn size(b:&mut [u8]) {let n=(b.len()-8) as u32;b[4..8].copy_from_slice(&n.to_le_bytes());}
fn chunk(b:&mut Vec<u8>,name:&[u8;4],d:&[u8]) {
    b.extend_from_slice(name);b.extend_from_slice(&(d.len() as u32).to_le_bytes());b.extend_from_slice(d);
    if d.len()%2!=0 {b.push(0)}
}
fn extended(b:&[u8],w:u32,h:u32,chunks:&[(&[u8;4],Vec<u8>)])->Vec<u8> {
    let mut x=b[..12].to_vec();
    let mut head=[0;10];
    head[4..7].copy_from_slice(&(w-1).to_le_bytes()[..3]);
    head[7..10].copy_from_slice(&(h-1).to_le_bytes()[..3]);
    chunk(&mut x,b"VP8X",&head);
    for (name,data) in chunks {chunk(&mut x,name,data);}
    x.extend_from_slice(&b[12..]);size(&mut x);x
}
fn physical(root:&Path,name:&str,b:&[u8])->PathBuf {
    let path=root.join(format!("{name}.webp"));
    let mut f=OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
    f.write_all(b).unwrap();f.sync_all().unwrap();path
}
fn digest(b:&[u8])->String {format!("{:x}",Sha256::digest(b))}
fn prepare(path:&Path,len:u64,hash:&str,stop:&watch::Receiver<()>)->File {
    let mut f=File::open(path).unwrap();
    let m=f.metadata().unwrap();assert!(m.is_file()&&m.len()==len);
    #[cfg(unix)] { use std::os::unix::fs::MetadataExt;let p=path.metadata().unwrap();assert_eq!((m.dev(),m.ino()),(p.dev(),p.ino())); }
    hash_witness::verify_sha256(&mut f,len,hash,WRITE,||active(stop)).unwrap();
    assert_eq!(f.stream_position().unwrap(),0);
    f
}
fn run_arm(j:usize,f:File,w:u32,h:u32,stop:&watch::Receiver<()>)->Checked<()> {
    if j==0 {old::check(f,w,h,stop)} else {new::check(f,w,h,stop)}
}
fn stat(n:&mut [u128])->Value {
    n.sort_unstable();let m=n.len();
    json!({"n":m,"p50_us":((n[m/2-1]+n[m/2]) as f64/2.)/1000.,"p95_us":n[(m*95).div_ceil(100)-1] as f64/1000.})
}
fn bench(path:&Path,b:&[u8],w:u32,h:u32,n:usize)->Value {
    let hsh=digest(b);let len=b.len() as u64;
    let (_signal,stop)=watch::channel(());
    let mut total=[Vec::new(),Vec::new()];let mut dec=[Vec::new(),Vec::new()];
    for i in 0..n {
        let mut results=[Ok(());2];
        for j in [i%2,(i+1)%2] {
            let begin=Instant::now();
            let f=prepare(path,len,&hsh,&stop);
            let start=Instant::now();
            results[j]=black_box(run_arm(j,f,w,h,&stop));
            let end=Instant::now();
            total[j].push((end-begin).as_nanos());
            dec[j].push((end-start).as_nanos());
        }
        assert_eq!(results[0],results[1]);assert!(results[0].is_ok(),"{results:?}");
    }
    let allocs=[0,1].map(|j| {
        let f=prepare(path,len,&hsh,&stop);
        measure_alloc(|| assert!(run_arm(j,f,w,h,&stop).is_ok()))
    });
    let after=fs::read(path).unwrap();assert_eq!(after,b);assert_eq!(digest(&after),hsh);
    json!({"bytes":len,"width":w,"height":h,"sha256":hsh,
        "decode_before":stat(&mut dec[0]),"decode_after":stat(&mut dec[1]),
        "verified_before":stat(&mut total[0]),"verified_after":stat(&mut total[1]),
        "alloc_before":allocs[0],"alloc_after":allocs[1]})
}
fn compare(path:&Path,b:&[u8],w:u32,h:u32)->Checked<()> {
    let (_signal,stop)=watch::channel(());let hsh=digest(b);let len=b.len() as u64;
    let a=old::check(prepare(path,len,&hsh,&stop),w,h,&stop);
    let z=new::check(prepare(path,len,&hsh,&stop),w,h,&stop);
    assert_eq!(a,z,"{}: {a:?} {z:?}",path.display());
    assert_eq!(fs::read(path).unwrap(),b);
    a
}
fn main() {
    let dir=std::env::args().nth(1).expect("owned new root");let root=Path::new(&dir);
    let one=webp(1,1,false);
    let normal=webp(640,360,true);
    let high=webp(1280,720,true);
    let meta=extended(&one,1,1,&[(b"EXIF",vec![42;7*1024*1024+1])]);
    let dense=extended(&one,1,1,&(0..8192).map(|_|(b"EXIF",vec![])).collect::<Vec<_>>());
    let dense_large=extended(&one,1,1,&(0..32768).map(|_|(b"EXIF",vec![])).collect::<Vec<_>>());
    let mut results=serde_json::Map::new();
    for (name,b,w,h,n) in [
        ("small",&one,1,1,80),("normal",&normal,640,360,40),("high",&high,1280,720,20),
        ("large_metadata",&meta,1,1,40),("dense_metadata",&dense,1,1,20),
        ("dense_large_fallback",&dense_large,1,1,20)
    ] {
        let p=physical(root,name,b);results.insert(name.into(),bench(&p,b,w,h,n));
    }
    let mut errors=vec![];
    errors.push(("truncated",one[..one.len()-1].to_vec()));
    errors.push(("tail",{let mut v=one.clone();v.push(0);v}));
    errors.push(("no_frame",{let mut v=one[..12].to_vec();chunk(&mut v,b"EXIF",b"data");size(&mut v);v}));
    errors.push(("oversized_chunk",{let mut v=one.clone();v[16..20].copy_from_slice(&u32::MAX.to_le_bytes());v}));
    errors.push(("unknown_chunk",{let mut v=one.clone();v[12..16].copy_from_slice(b"XXXX");v}));
    errors.push(("two_frames",{let mut v=one.clone();v.extend_from_slice(&one[12..]);size(&mut v);v}));
    errors.push(("wrong_canvas",extended(&one,2,1,&[])));
    errors.push(("animation",{let mut v=extended(&one,1,1,&[]);v[20]=2;v}));
    errors.push(("odd_pad",{let mut v=extended(&one,1,1,&[(b"EXIF",b"abc".to_vec())]);v[41]=1;v}));
    errors.push(("bad_signature",{let mut v=one.clone();v[20]^=0xff;v}));
    errors.push(("oversize_file",vec![0;(BYTE_LIMIT+1) as usize]));
    errors.push(("short_header",vec![1,2,3]));
    let mut fixed_errors=0;
    for (name,b) in errors {let p=physical(root,name,&b);assert!(compare(&p,&b,1,1).is_err());fixed_errors+=1;}
    // New input-only mutation stress: every byte in the original small
    // valid container, each of eight bit flips, both physical resets.
    let mut mutations=0;let mut accepted=0;
    for i in 0..one.len() {for bit in 0..8 {
        let mut b=one.clone();b[i]^=1<<bit;
        let p=physical(root,&format!("mut-{i}-{bit}"),&b);
        if compare(&p,&b,1,1).is_ok(){accepted+=1}
        mutations+=1;
    }}
    // A matched physical mutation panel above the production stream
    // threshold. Cover both RIFF/chunk headers, odd pad, compressed frame,
    // tail and ignored metadata bytes (the exact witness still hashes them).
    let stream_payload=128*1024+1;
    let stream=extended(&one,1,1,&[(b"EXIF",vec![42;stream_payload])]);
    assert!(stream.len()>128*1024);
    let mut positions=std::collections::BTreeSet::new();
    positions.extend(0..42);
    positions.extend(stream.len()-one.len()..stream.len());
    positions.extend([38+stream_payload/2,38+stream_payload]);
    let mut streaming_mutations=0;let mut streaming_accepted=0;
    for i in positions {for bit in 0..8 {
        let mut b=stream.clone();b[i]^=1<<bit;
        let p=physical(root,&format!("stream-mut-{i}-{bit}"),&b);
        if compare(&p,&b,1,1).is_ok(){streaming_accepted+=1}
        streaming_mutations+=1;
    }}
    let mut stream_errors=0;
    for (name,b) in [("stream-tail",{let mut b=stream.clone();b.push(0);b}),
                     ("stream-truncated",stream[..stream.len()-1].to_vec())] {
        let p=physical(root,name,&b);
        assert!(compare(&p,&b,1,1).is_err());stream_errors+=1;
    }
    let p=physical(root,"stream-wrong-dim",&stream);
    assert!(compare(&p,&stream,2,1).is_err());stream_errors+=1;
    let (signal,stop)=watch::channel(());signal.send(()).unwrap();
    for p in [root.join("small.webp"),root.join("large_metadata.webp")] {
        assert_eq!(old::check(File::open(&p).unwrap(),1,1,&stop),Err(CANCEL));
        assert_eq!(new::check(File::open(&p).unwrap(),1,1,&stop),Err(CANCEL));
    }
    println!("{}",serde_json::to_string_pretty(&json!({"bench":results,"malformed_fixtures":fixed_errors,
       "mutation_cases":mutations,"mutation_accepted_both":accepted,
       "stream_mutation_cases":streaming_mutations,"stream_mutation_accepted_both":streaming_accepted,
       "stream_malformed_fixtures":stream_errors,"pre_cancel":4})).unwrap());

}
