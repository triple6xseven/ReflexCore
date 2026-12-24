#![allow(dead_code)]
mod before {pub mod local_files;pub mod windows;pub mod scan_walk;}
mod after {pub mod local_files;pub mod windows;pub mod scan_walk;}
mod host;
use std::{alloc::{GlobalAlloc, Layout,System},fs::{self,File},path::{Path,PathBuf},os::unix::ffi::OsStringExt,hash::{Hash,Hasher},sync::atomic::{AtomicBool,AtomicU64,AtomicUsize,Ordering},time::Instant};
use serde_json::{Value,json};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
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
fn cpu_now()->u64{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u64)*1_000_000_000+ts.tv_nsec as u64}
fn fields(name:&str,directory:bool,size:Option<i64>,created:Option<i64>,modified:Option<i64>,attributes:u32,identity:Option<&str>,key:&str,ext:&str)->u64{
    let mut h=std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut h);directory.hash(&mut h);size.hash(&mut h);created.hash(&mut h);modified.hash(&mut h);attributes.hash(&mut h);identity.hash(&mut h);key.hash(&mut h);ext.hash(&mut h);h.finish()
}
fn left(entry:&before::windows::Observation)->u64{
    fields(&entry.name,entry.directory,entry.size,entry.created,entry.modified,entry.attributes,entry.identity.as_deref(),&before::windows::fold(&entry.name),&before::scan_walk::extension(&entry.name,entry.directory))
}
fn right(entry:&after::windows::Observation)->u64{
    fields(&entry.name,entry.directory,entry.size,entry.created,entry.modified,entry.attributes,entry.identity.as_deref(),&after::windows::fold(&entry.name),&after::scan_walk::extension(&entry.name,entry.directory))
}
fn trace_left(entry:Option<before::windows::Child>)->(u8,u64){match entry{Some(before::windows::Child::Entry(e))=>(1,left(&e)),Some(before::windows::Child::Skipped)=>(2,0),None=>(0,0)}}
fn trace_right(entry:Option<after::windows::Child>)->(u8,u64){match entry{Some(after::windows::Child::Entry(e))=>(1,right(&e)),Some(after::windows::Child::Skipped)=>(2,0),None=>(0,0)}}
fn parity(name:&str,raw:host::Native)->Result<()>{
    let a=before::windows::native(name.into(),raw)?;
    let b=after::windows::native(name.into(),raw)?;
    // Direct field tuple including all physical ID and metadata, not only hash.
    let a=a.map(|c|match c{before::windows::Child::Entry(e)=>Some((e.name,e.directory,e.size,e.created,e.modified,e.attributes,e.identity)),before::windows::Child::Skipped=>None});
    let b=b.map(|c|match c{after::windows::Child::Entry(e)=>Some((e.name,e.directory,e.size,e.created,e.modified,e.attributes,e.identity)),after::windows::Child::Skipped=>None});
    assert_eq!(a,b,"native observation {name:?}");Ok(())
}
fn check_name(s:&str){
    assert_eq!(before::local_files::index_name(s),after::local_files::index_name(s),"device guard {s:?}");
    assert_eq!(before::windows::excluded(s),after::windows::excluded(s),"excluded guard {s:?}");
    assert_eq!(before::windows::fold(s),after::windows::fold(s),"fold {s:?}");
}
fn make_fixture(folder:&Path)->Result<()>{
    fs::create_dir(folder)?;
    for d in 0..8{
        let dir=folder.join(format!("project{d:02}"));fs::create_dir(&dir)?;
        for i in 0..512{
            let tag=match i%10 {0=>"архив",1=>"résumé",2=>"資料",_=>"build-artifact"};
            let f=dir.join(format!("{tag}-{i:05}.txt"));fs::write(f,[i as u8;32])?;
        }
    }
    for name in ["CON","cOm¹.txt","LPT9.log","trailing.","trailing ",".AWS","$RECYCLE.BIN","Com10.txt","normal.txt","clock$.txt","NUL.foo"]{fs::write(folder.join(name),b"adverse")?;}
    fs::create_dir(folder.join(".SSH"))?;fs::write(folder.join(".SSH").join("ignored.txt"),b"ignored")?;
    fs::create_dir(folder.join("private-store"))?;fs::write(folder.join("private-store").join("ignored.txt"),b"ignored")?;
    std::os::unix::fs::symlink(folder.join("project00"),folder.join("link"))?;
    fs::write(folder.join(std::ffi::OsString::from_vec(vec![b'x',0xff])),b"invalid UTF-8")?;
    Ok(())
}
#[derive(Default)]struct Recorder<'a>{dirs:usize,entries:usize,hash:u64,records:Vec<(usize,u64)>,take_records:bool,stop:Option<(&'a AtomicBool,usize)>}
impl Recorder<'_>{
    fn dir(&mut self,key:String)->usize{self.dirs+=1;let mut h=std::collections::hash_map::DefaultHasher::new();key.hash(&mut h);self.hash=self.hash.wrapping_add(h.finish());self.dirs}
    fn row(&mut self,parent:usize,code:u64){self.entries+=1;self.hash=self.hash.wrapping_add(code);if self.take_records{self.records.push((parent,code))}
        if let Some((flag,n))=self.stop{if self.entries==n{flag.store(true,Ordering::Release)}}}
}
impl before::scan_walk::Sink for Recorder<'_>{
    type DirectoryId=usize;
    fn directory(&mut self,_:&str,key:String)->Result<usize>{Ok(self.dir(key))}
    fn entry(&mut self,p:usize,e:before::windows::Observation,h:Option<&File>)->Result<()>{assert!(h.is_some());self.row(p,left(&e));Ok(())}
    fn totals(&mut self,_:usize,_:&before::scan_walk::Totals)->Result<()>{Ok(())}
}
impl after::scan_walk::Sink for Recorder<'_>{
    type DirectoryId=usize;
    fn directory(&mut self,_:&str,key:String)->Result<usize>{Ok(self.dir(key))}
    fn entry(&mut self,p:usize,e:after::windows::Observation,h:Option<&File>)->Result<()>{assert!(h.is_some());self.row(p,right(&e));Ok(())}
    fn totals(&mut self,_:usize,_:&after::scan_walk::Totals)->Result<()>{Ok(())}
}
fn walk(root:&Path,candidate:bool,flag:&AtomicBool,sink:&mut Recorder)->Result<(i64,i64,i64,i64)>{
    let mut p=root.to_owned();let fd=host::open_directory(root)?;let private=root.join("private-store");
    if candidate{
        let v=after::scan_walk::run(&mut p,fd,&private,flag,sink)?;
        Ok((v.totals.files,v.totals.logical,v.dirs,v.skipped))
    }else{
        let v=before::scan_walk::run(&mut p,fd,&private,flag,sink)?;
        Ok((v.totals.files,v.totals.logical,v.dirs,v.skipped))
    }
}
fn paired_walk(root:&Path)->Result<()>{
    let mut a=Recorder{take_records:true,..Default::default()};let mut b=Recorder{take_records:true,..Default::default()};
    let c=AtomicBool::new(false);let count=host::counts();
    let x=walk(root,false,&c,&mut a)?;let middle=host::counts();let y=walk(root,true,&c,&mut b)?;let end=host::counts();
    assert_eq!(x,y);assert_eq!(a.hash,b.hash);a.records.sort();b.records.sort();assert_eq!(a.records,b.records);
    assert_eq!(x.0,4098);assert_eq!(x.1,4096*32+2*7);assert_eq!(x.2,9);
    for i in 0..4{assert_eq!(middle[i]-count[i],end[i]-middle[i])}
    eprintln!("physical summary {x:?}; host probe deltas {:?}",std::array::from_fn::<_,4,_>(|i|middle[i]-count[i]));
    for candidate in [false,true]{
        let c=AtomicBool::new(true);let mut sink=Recorder::default();assert!(walk(root,candidate,&c,&mut sink).is_err());assert_eq!(sink.entries,0);
        let c=AtomicBool::new(false);let mut sink=Recorder{stop:Some((&c,17)),..Default::default()};
        assert!(walk(root,candidate,&c,&mut sink).is_err());assert!(c.load(Ordering::Relaxed));assert_eq!(sink.entries,17);
    }
    Ok(())
}
fn replacement(folder:&Path,candidate:bool)->Result<()>{
    fs::create_dir(folder)?;let root=folder.join("root");fs::create_dir(&root)?;
    let child=root.join("replace-child");fs::create_dir(&child)?;fs::write(child.join("old.txt"),b"old")?;
    host::SWAP.store(true,Ordering::Relaxed);let mut sink=Recorder::default();
    let summary=walk(&root,candidate,&AtomicBool::new(false),&mut sink)?;
    assert!(!host::SWAP.load(Ordering::Relaxed));assert_eq!(summary,(0,0,1,1));assert_eq!(sink.entries,0);
    assert!(folder.join("retired-original/old.txt").exists());assert!(child.join("new.txt").exists());Ok(())
}
fn gather(root:&Path)->Result<Vec<(String,host::Native)>>{
    let mut out=Vec::new();
    for dir in fs::read_dir(root)?{let dir=dir?;if dir.file_name().to_string_lossy().starts_with("project"){
        for e in fs::read_dir(dir.path())?{let e=e?;let m=fs::symlink_metadata(e.path())?;out.push((e.file_name().into_string().unwrap(),host::Native::capture(&m)));}
    }}
    Ok(out)
}
fn replay(records:&[(String,host::Native)],candidate:bool,n:usize)->u64{
    let mut hash=0u64;for i in 0..n{
        let (name,raw)=&records[i%records.len()];
        let v=if candidate{trace_right(after::windows::native(name.clone(),*raw).unwrap())}else{trace_left(before::windows::native(name.clone(),*raw).unwrap())};
        hash=hash.wrapping_add(v.1);std::hint::black_box(v.0);
    }hash
}
#[derive(Clone,Copy)]struct Sample{wall:f64,cpu:f64,allocs:u64,bytes:u64,peak:usize,probes:[u64;4]}
fn sample(run:impl FnOnce()->u64)->Sample{
    let base=LIVE.load(Ordering::Relaxed);PEAK.store(base,Ordering::Relaxed);let a=ALLOCS.load(Ordering::Relaxed);let b=BYTES.load(Ordering::Relaxed);let probes=host::counts();
    let start=Instant::now();let cpu=cpu_now();std::hint::black_box(run());
    Sample{wall:start.elapsed().as_secs_f64()*1000.,cpu:(cpu_now()-cpu)as f64/1e6,
        allocs:ALLOCS.load(Ordering::Relaxed)-a,bytes:BYTES.load(Ordering::Relaxed)-b,peak:PEAK.load(Ordering::Relaxed)-base,
        probes:std::array::from_fn(|i|host::counts()[i]-probes[i])}
}
fn report(samples:&[Sample])->Value{
    let stat=|f:fn(&Sample)->f64|{let mut v:Vec<_>=samples.iter().map(f).collect();v.sort_by(f64::total_cmp);json!({"p50":v[(v.len()-1)/2],"p95":v[((v.len()*95).div_ceil(100)-1).min(v.len()-1)]})};
    json!({"wall_ms":stat(|s|s.wall),"thread_cpu_ms":stat(|s|s.cpu),"heap_peak_delta_bytes":stat(|s|s.peak as f64),"allocations":stat(|s|s.allocs as f64),"allocated_bytes":stat(|s|s.bytes as f64),"host_probes_per_run":samples[0].probes})
}
fn bench(a:impl Fn()->u64,b:impl Fn()->u64,rounds:usize)->Value{
    assert_eq!(a(),b());sample(&a);sample(&b);let mut va=Vec::new();let mut vb=Vec::new();
    for i in 0..rounds{if i%2==0{va.push(sample(&a));vb.push(sample(&b))}else{vb.push(sample(&b));va.push(sample(&a))}}
    assert!(va.iter().chain(&vb).all(|s|s.probes==va[0].probes));
    json!({"rounds":rounds,"before":report(&va),"after":report(&vb)})
}
fn main()->Result<()>{
    let mut args=std::env::args().skip(1);let dir=args.next().unwrap();let rounds=args.next().map(|x|x.parse().unwrap()).unwrap_or(15);
    let folder=Path::new(&dir);fs::create_dir_all(folder)?;
    let root=folder.join("tree");make_fixture(&root)?;
    paired_walk(&root)?;replacement(&folder.join("swap-before"),false)?;replacement(&folder.join("swap-after"),true)?;
    let mut names=0;
    for stem in ["CON","PRN","AUX","NUL","CONIN$","CONOUT$","CLOCK$","CoM","Lpt","ß","ı","K","Σ","а","資料",".ssh",".gnupg",".aws",".azure",".kube",".password-store",".codex",".git-credentials","vault","protect","credentials","system volume information","$recycle.bin"]{
        for tail in ["","0","9","10","¹","²","³","⁴","９","\u{2003}",".txt"," ",".","/x","\\x","\u{7f}","\0"]{
            for prefix in [stem.to_lowercase(),stem.to_uppercase(),stem.into()]{
                check_name(&format!("{prefix}{tail}"));names+=1;
            }
        }
    }
    for scalar in (0..=0x10ffff).filter_map(char::from_u32){
        let s=scalar.to_string();check_name(&s);names+=1;
    }
    let raw=host::Native{FileAttributes:32,FileId:host::Identifier{Identifier:[9;16]},EndOfFile:123,CreationTime:0,LastWriteTime:100};
    let mut observations=0;
    for attributes in [0,16,32,0x400,0x1000,0x40000,0x400000]{
        for id in [[0;16],[1;16],[255;16]]{for name in [".","..","COM¹.txt","資料.txt","vault","ok.txt","trailing."]{
            parity(name,host::Native{FileAttributes:attributes,FileId:host::Identifier{Identifier:id},EndOfFile:-1,..raw})?;observations+=1;
        }}
    }
    for value in 0..=255u8{
        let id=[value;16];assert_eq!(before::windows::hex_id(id),after::windows::hex_id(id));
        assert_eq!(after::windows::hex_id(id),format!("{value:02x}").repeat(16));
    }
    let records=gather(&root)?;assert_eq!(records.len(),4096);
    for (name,raw) in &records{parity(name,*raw)?;observations+=1;}
    // Physical fallback metadata path, no fabricated file ID.
    let m=fs::metadata(root.join("normal.txt"))?;
    assert_eq!(trace_left(before::windows::fallback("normal.txt".into(),m.clone())?),trace_right(after::windows::fallback("normal.txt".into(),m)?));
    if rounds==0 {println!("qualification: {names} guards/folds, {observations} observations");return Ok(())}
    let physical=bench(||{let mut s=Recorder::default();walk(&root,false,&AtomicBool::new(false),&mut s).unwrap();s.hash},
        ||{let mut s=Recorder::default();walk(&root,true,&AtomicBool::new(false),&mut s).unwrap();s.hash},rounds);
    let native=bench(||replay(&records,false,1_000_000),||replay(&records,true,1_000_000),rounds);
    let output=json!({"name_guard_fold_parity":names,"native_observation_parity":observations,"hex_byte_controls":256,
        "physical_scan_file_entries":4098,"stop_cases":4,"real_replacement_cases":2,"fallback_parity":1,"physical_scan":physical,"native_replay":native});
    fs::write(folder.join("result.json"),serde_json::to_string_pretty(&output)?)?;println!("{output}");Ok(())
}
