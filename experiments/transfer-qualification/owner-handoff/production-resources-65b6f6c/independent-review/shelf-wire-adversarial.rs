#![allow(dead_code)]
mod before; mod after; mod fixed; mod media;
mod pixels; mod vision { pub(crate) mod clip {pub(crate) use crate::pixels::Pixels;}}
// Admit the isolated UHD fixture's existing decode budget; no simulated Windows resource claim.
mod neural_runtime {
    pub struct Headroom {pub available:usize,pub commit:usize}
    pub fn local_resource_headroom()->Result<Headroom,()> {Ok(Headroom{available:1024*1024*1024,commit:1024*1024*1024})}
}
use std::{alloc::{GlobalAlloc, Layout,System}, fs::{self,File},io::{BufRead,Seek,Read,Write,Cursor},os::unix::fs::MetadataExt,
    os::fd::AsRawFd,path::Path,sync::atomic::{AtomicU64,AtomicUsize,Ordering},time::Instant};
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use png::{ColorType,BitDepth};
use base64::{Engine,engine::general_purpose::STANDARD};
type Checked<T>=Result<T,&'static str>;
const UNAVAILABLE:&str="unavailable";
struct Image{width:u32,height:u32,alpha:bool,pixels:Vec<u8>}
enum WebpUse{Preview}
impl Image{fn decode(_:Vec<u8>,_:WebpUse)->Checked<Self>{panic!("PNG-only host fixture")}}
static CAPTURES:AtomicU64=AtomicU64::new(0);
#[derive(Clone,PartialEq,Eq)]
struct Stamp{device:u64,inode:u64,physical:[u8;32],modified:i64,modified_ns:i64,created:i64,created_ns:i64,bytes:u64}
impl Stamp {
    // Host fixture witness only: immutable fd identity, linked regular file,
    // resolved fd path and times. Production Windows Stamp is untouched.
    fn capture(file:&File)->Option<Self>{
        CAPTURES.fetch_add(1,Ordering::Relaxed);
        let m=file.metadata().ok()?;
        if !m.is_file() || m.nlink()!=1{return None}
        let path=fs::read_link(format!("/proc/self/fd/{}",file.as_raw_fd())).ok()?;
        Some(Self{device:m.dev(),inode:m.ino(),physical:Sha256::digest(path.as_os_str().as_encoded_bytes()).into(),modified:m.mtime(),
            modified_ns:m.mtime_nsec(),created:m.ctime(),created_ns:m.ctime_nsec(),bytes:m.len()})
    }
}
struct Counting;
static ALLOCS: AtomicU64=AtomicU64::new(0);
static BYTES: AtomicU64=AtomicU64::new(0);
static LIVE: AtomicUsize=AtomicUsize::new(0);
static PEAK: AtomicUsize=AtomicUsize::new(0);
fn increase(n:usize){let live=LIVE.fetch_add(n,Ordering::Relaxed)+n;PEAK.fetch_max(live,Ordering::Relaxed);}
fn dec(n:usize){LIVE.fetch_sub(n,Ordering::Relaxed);}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){ALLOCS.fetch_add(1,Ordering::Relaxed);BYTES.fetch_add(l.size() as u64,Ordering::Relaxed);increase(l.size())}p}
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8 {let p=System.alloc_zeroed(l);if !p.is_null(){ALLOCS.fetch_add(1,Ordering::Relaxed);BYTES.fetch_add(l.size() as u64,Ordering::Relaxed);increase(l.size())}p}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 {let next=System.realloc(p,l,n);if !next.is_null(){ALLOCS.fetch_add(1,Ordering::Relaxed);BYTES.fetch_add(n as u64,Ordering::Relaxed);if n>=l.size(){increase(n-l.size())}else{dec(l.size()-n)}}next}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){dec(l.size());System.dealloc(p,l)}
}
#[global_allocator] static ALLOC:Counting=Counting;
fn pixel(x:u32,y:u32)->[u8;4]{
    // Alternating smooth regions / sharper edges / transparent boundaries.
    let z=((x*31+y*17+(x^y)*13) & 255) as u8;
    [z.wrapping_add((x/24) as u8),z.wrapping_add((y/17)as u8),z.wrapping_mul(3),if (x/19+y/11)%5==0{0}else{(x^y)as u8}]
}
fn data(w:u32,h:u32,color:ColorType)->Vec<u8>{
    let mut out=Vec::with_capacity((w*h) as usize*color.samples());
    for y in 0..h {for x in 0..w{
        let p=pixel(x,y);
        match color {ColorType::Grayscale=>out.push(p[0]),ColorType::GrayscaleAlpha=>out.extend([p[0],p[3]]),ColorType::Rgb=>out.extend(&p[..3]),ColorType::Rgba=>out.extend(p),_=>unreachable!()}
    }}out
}
fn normal(w:u32,h:u32,c:ColorType)->Vec<u8>{ encode(w,h,c,BitDepth::Eight,&data(w,h,c),None,None) }
fn encode(w:u32,h:u32,c:ColorType,depth:BitDepth,raw:&[u8],palette:Option<Vec<u8>>,transparency:Option<Vec<u8>>)->Vec<u8>{
    let mut out=Vec::new();let mut e=png::Encoder::new(&mut out,w,h);
    e.set_color(c);e.set_depth(depth);e.set_compression(png::Compression::Fast);
    if let Some(p)=palette{e.set_palette(p)}if let Some(t)=transparency{e.set_trns(t)}
    let mut writer=e.write_header().unwrap();writer.write_image_data(raw).unwrap();writer.finish().unwrap();out
}
fn animated()->Vec<u8>{
    let mut out=Vec::new();let mut e=png::Encoder::new(&mut out,2,2);
    e.set_color(ColorType::Rgba);e.set_depth(BitDepth::Eight);e.set_animated(2,0).unwrap();
    let mut writer=e.write_header().unwrap();writer.write_image_data(&[40;16]).unwrap();writer.write_image_data(&[80;16]).unwrap();writer.finish().unwrap();out
}
fn chunk(out:&mut Vec<u8>,tag:&[u8;4],body:&[u8]){
    out.extend((body.len() as u32).to_be_bytes());out.extend(tag);out.extend(body);
    let mut crc=crc32fast::Hasher::new();crc.update(tag);crc.update(body);out.extend(crc.finalize().to_be_bytes());
}
fn adam7(w:u32,h:u32)->Vec<u8>{
    let mut raw=Vec::new();
    for (&(x0,y0),&(dx,dy)) in [(0,0),(4,0),(0,4),(2,0),(0,2),(1,0),(0,1)].iter().zip(&[(8,8),(8,8),(4,8),(4,4),(2,4),(2,2),(1,2)]){
        if x0>=w {continue}
        for y in (y0..h).step_by(dy){raw.push(0);for x in (x0..w).step_by(dx){raw.extend(pixel(x,y));}}
    }
    let mut z=flate2::write::ZlibEncoder::new(Vec::new(),flate2::Compression::fast());z.write_all(&raw).unwrap();let zipped=z.finish().unwrap();
    let mut out=b"\x89PNG\r\n\x1a\n".to_vec();let mut head=Vec::new();head.extend(w.to_be_bytes());head.extend(h.to_be_bytes());head.extend([8,6,0,0,1]);
    chunk(&mut out,b"IHDR",&head);chunk(&mut out,b"IDAT",&zipped);chunk(&mut out,b"IEND",&[]);out
}
fn digest(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn run(path:&Path,stamp:&Stamp,sha:&str,candidate:bool,bounds:(usize,usize))->Checked<Value>{
    let mut f=File::open(path).unwrap();
    if candidate{after::frame(path,stamp,sha,&mut f,bounds)}else{before::frame(path,stamp,sha,&mut f,bounds)}
}
fn compare(path:&Path,bytes:&[u8],bounds:(usize,usize),good:bool)->Option<Value>{
    fs::write(path,bytes).unwrap();let s=Stamp::capture(&File::open(path).unwrap()).unwrap();let sha=digest(bytes);
    let old=run(path,&s,&sha,false,bounds);let new=run(path,&s,&sha,true,bounds);
    assert_eq!(old,new,"parity len={} bounds={bounds:?}",bytes.len());
    assert_eq!(old.is_ok(),good,"expected validity bytes={} reply={old:?}",bytes.len());
    old.ok()
}
fn oracle_rgba(reply:&Value,w:u32,h:u32){
    let tw=reply["width"].as_u64().unwrap() as u32;let th=reply["height"].as_u64().unwrap() as u32;
    let observed=STANDARD.decode(reply["pbgra"].as_str().unwrap()).unwrap();
    let mut expected=Vec::new();
    for y in 0..th {for x in 0..tw {
        let mut totals=[0u64;4];let mut n=0u64;
        for sy in y*h/th..(y+1)*h/th{for sx in x*w/tw..(x+1)*w/tw{
            let [r,g,b,a]=pixel(sx,sy);n+=1;
            for (i,c) in [b,g,r,255].iter().enumerate(){totals[i]+=u64::from(*c)*u64::from(a)}
        }}
        expected.extend(totals.map(|v|((v+255*n/2)/(255*n))as u8));
    }}
    assert_eq!(observed,expected);
}
fn bounds_and_late_animation(path:&Path, source:&[u8]){
    fs::write(path,source).unwrap();let sha=digest(source);let stamp=Stamp::capture(&File::open(path).unwrap()).unwrap();
    for bounds in [(0,1),(1,0),(225,1),(1,161),(usize::MAX,usize::MAX)] {
        assert_eq!(run(path,&stamp,&sha,true,bounds),Err("unsupported"));
    }
    // A CRC-correct acTL placed after image data must not be interpreted
    // as a static preview. The terminal PNG check covers late discoveries.
    for (tag,body) in [(b"acTL",&[0,0,0,2,0,0,0,0][..]),(b"fcTL",&[0;26][..]),(b"fdAT",&[0;4][..])] {
        let mut late=source[..source.len()-12].to_vec();
        chunk(&mut late,tag,body);late.extend(&source[source.len()-12..]);
        fs::write(path,&late).unwrap();let sha=digest(&late);let stamp=Stamp::capture(&File::open(path).unwrap()).unwrap();
        let a=run(path,&stamp,&sha,false,(96,64));let b=run(path,&stamp,&sha,true,(96,64));
        assert!(b.is_err());
        assert!(after::subject("png", late,257,163).is_err());
        eprintln!("late animation {:?}: old rejects={}, new rejects={}",tag,a.is_err(),b.is_err());
    }
}
fn integrity(path:&Path,bytes:&[u8]){
    fs::write(path,bytes).unwrap();let sha=digest(bytes);let stamp=Stamp::capture(&File::open(path).unwrap()).unwrap();
    for candidate in [false,true]{
        assert_eq!(run(path,&stamp,&"0".repeat(64),candidate,(96,64)),Err(UNAVAILABLE));
    }
    // Same-size bytes different from the admitted digest.
    let mut changed=bytes.to_vec();let last=changed.len()-1;changed[last]^=1;fs::write(path,&changed).unwrap();
    for candidate in [false,true]{
        let current=Stamp::capture(&File::open(path).unwrap()).unwrap();
        assert_eq!(run(path,&current,&sha,candidate,(96,64)),Err(UNAVAILABLE));
    }
    fs::write(path,bytes).unwrap();let stale=Stamp::capture(&File::open(path).unwrap()).unwrap();
    let replacement=path.with_extension("other");fs::rename(path,&replacement).unwrap();fs::write(path,bytes).unwrap();
    for candidate in [false,true]{
        assert_eq!(run(path,&stale,&sha,candidate,(96,64)),Err(UNAVAILABLE));
    }
    fs::remove_file(replacement).unwrap();
    let current=Stamp::capture(&File::open(path).unwrap()).unwrap();let alias=path.with_extension("alias");fs::hard_link(path,&alias).unwrap();
    for candidate in [false,true]{
        assert_eq!(run(path,&current,&sha,candidate,(96,64)),Err(UNAVAILABLE));
    }
    fs::remove_file(alias).unwrap();
}
fn cpu_now()->u64{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u64)*1_000_000_000+ts.tv_nsec as u64}
#[derive(Clone,Copy)] struct Sample{wall:f64,cpu:f64,allocs:u64,bytes:u64,peak:usize,captures:u64}
fn sample(path:&Path,stamp:&Stamp,sha:&str,candidate:bool,bounds:(usize,usize))->Sample{
    let live=LIVE.load(Ordering::Relaxed);PEAK.store(live,Ordering::Relaxed);
    let a=ALLOCS.load(Ordering::Relaxed);let b=BYTES.load(Ordering::Relaxed);let c=CAPTURES.load(Ordering::Relaxed);
    let start=Instant::now();let cpu=cpu_now();let r=run(path,stamp,sha,candidate,bounds).unwrap();std::hint::black_box(r);
    Sample{wall:start.elapsed().as_secs_f64()*1000.,cpu:(cpu_now()-cpu)as f64/1e6,allocs:ALLOCS.load(Ordering::Relaxed)-a,bytes:BYTES.load(Ordering::Relaxed)-b,
        peak:PEAK.load(Ordering::Relaxed)-live,captures:CAPTURES.load(Ordering::Relaxed)-c}
}
fn report(samples:&[Sample])->Value{
    let stat=|f:fn(&Sample)->f64|{let mut v:Vec<_>=samples.iter().map(f).collect();v.sort_by(f64::total_cmp);json!({"p50":v[(v.len()-1)/2],"p95":v[((v.len()*95).div_ceil(100)-1).min(v.len()-1)]})};
    json!({"wall_ms":stat(|s|s.wall),"thread_cpu_ms":stat(|s|s.cpu),"heap_peak_delta_bytes":stat(|s|s.peak as f64),"allocations":stat(|s|s.allocs as f64),"allocated_bytes":stat(|s|s.bytes as f64),"stamp_captures":stat(|s|s.captures as f64)})
}
fn bench(path:&Path,bytes:&[u8],rounds:usize,bounds:(usize,usize))->Value{
    compare(path,bytes,bounds,true);let stamp=Stamp::capture(&File::open(path).unwrap()).unwrap();let sha=digest(bytes);
    sample(path,&stamp,&sha,false,bounds);sample(path,&stamp,&sha,true,bounds);
    let mut a=Vec::new();let mut b=Vec::new();
    for i in 0..rounds {
        if i%2==0{a.push(sample(path,&stamp,&sha,false,bounds));b.push(sample(path,&stamp,&sha,true,bounds))}
        else{b.push(sample(path,&stamp,&sha,true,bounds));a.push(sample(path,&stamp,&sha,false,bounds))}
    }
    assert!(a.iter().chain(&b).all(|s|s.captures==2));
    json!({"rounds":rounds,"compressed_bytes":bytes.len(),"bounds":bounds,"before":report(&a),"after":report(&b)})
}

struct Key { id:String,item:String,revision:u64 }
struct Receipt { output:std::path::PathBuf,stamp:Stamp,sha256:String,expires:u64 }
impl Receipt {fn pin(&self)->Option<((),File)>{Some(((),File::open(&self.output).ok()?))}}
struct Selected{key:Key,receipt:Receipt,current:bool}
impl Selected{fn while_current<T>(&self,f:impl FnOnce()->Checked<T>)->Checked<T>{if self.current{f()}else{Err("conflict")}}}
fn selected(path:&Path,bytes:&[u8])->Selected{
    Selected{key:Key{id:"f".repeat(32),item:"a".repeat(32),revision:u64::MAX},
       receipt:Receipt{output:path.to_owned(),stamp:Stamp::capture(&File::open(path).unwrap()).unwrap(),sha256:digest(bytes),expires:u64::MAX},current:true}
}

fn main(){
    let dir=std::env::args().nth(1).unwrap();let p=Path::new(&dir);fs::create_dir_all(p).unwrap();let path=p.join("synthetic.png");
    let mut rows=Vec::new();let cases=[(191,160),(192,160),(224,136),(224,137),(207,148),(192,159),(173,177),(160,224),(8192,1),(1,8192),(1,1),(997,643),(513,487),(640,360)];
    let mut metadata_checks=0;let mut stamp_checks=0;let mut shape_changes=0;
    for (w,h) in cases {
        let bytes=normal(w,h,ColorType::Rgba);fs::write(&path,&bytes).unwrap();
        let old=before::render(selected(&path,&bytes));let stage=after::render(selected(&path,&bytes));assert_eq!(old,stage);
        let original=after::dimensions_only(w as usize,h as usize,(224,160));let new=fixed::dimensions_only(w as usize,h as usize,(224,160));
        shape_changes+=usize::from(original!=new);
        let every_stamp=selected(&path,&bytes).receipt.stamp;
        for (rev,expiry) in [(1,1),(i64::MAX as u64,253402300799999),(u64::MAX,u64::MAX)] {
            let mut q=selected(&path,&bytes);q.key.revision=rev;q.receipt.expires=expiry;
            let response=fixed::render(q).unwrap();let v:Value=serde_json::from_slice(&response).unwrap();
            assert!(response.len()+1<163840);
            assert_eq!(v.as_object().unwrap().len(),10);
            assert_eq!(v["revision"].as_u64(),Some(rev));assert_eq!(v["expires_utc_ms"].as_u64(),Some(expiry));
            assert_eq!(v["id"].as_str(),Some("ffffffffffffffffffffffffffffffff"));assert_eq!(v["item"].as_str(),Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
            assert_eq!(v["width"].as_u64(),Some(new.0 as u64));assert_eq!(v["height"].as_u64(),Some(new.1 as u64));
            assert!(new.0*new.1<=30624);oracle_rgba(&v,w,h);
            if rev==u64::MAX{rows.push(json!({"source":[w,h],"before":original,"after":new,"wire_with_newline":response.len()+1,"base_accepted":old.is_ok()}));}
            metadata_checks+=1;
        }
        // Rewrite identical bytes after admission: digest still matches, timestamp
        // witness does not. This exercises the production Stamp check calls through
        // the fixture's independent POSIX witness, not Windows file authority.
        let mut stale=selected(&path,&bytes);assert_eq!(stale.receipt.stamp==every_stamp,true);
        std::thread::sleep(std::time::Duration::from_millis(3));fs::write(&path,&bytes).unwrap();
        let now=Stamp::capture(&File::open(&path).unwrap()).unwrap();
        assert!(now!=every_stamp,"fresh witness expected changed timestamp");
        assert_eq!(fixed::render(stale),Err(UNAVAILABLE));stamp_checks+=1;
        let mut stale=selected(&path,&bytes);stale.current=false;assert_eq!(fixed::render(stale),Err("conflict"));stamp_checks+=1;
    }
    let legal=normal(3,3,ColorType::Rgba);
    let mut dimension_refusals=0;
    for (w,h) in [(0u32,1u32),(1,0),(8193,1),(1,8193),(8192,8192),(u32::MAX,1)] {
        let mut b=legal.clone();b[16..20].copy_from_slice(&w.to_be_bytes());b[20..24].copy_from_slice(&h.to_be_bytes());
        let crc=crc32fast::hash(&b[12..29]);b[29..33].copy_from_slice(&crc.to_be_bytes());fs::write(&path,&b).unwrap();
        assert!(fixed::render(selected(&path,&b)).is_err());dimension_refusals+=1;
    }
    println!("{}",serde_json::to_string_pretty(&json!({"actual_shapes":rows,"metadata_checks":metadata_checks,"stamp_and_current_checks":stamp_checks,"invalid_dimensions_refused":dimension_refusals,"changed_shapes":shape_changes})).unwrap());
}
