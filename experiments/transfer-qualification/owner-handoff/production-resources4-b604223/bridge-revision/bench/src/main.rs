use std::{alloc::{GlobalAlloc, Layout,System},sync::atomic::{AtomicUsize,Ordering::Relaxed},hint::black_box,path::{Path,PathBuf},fs,collections::{BTreeMap,BTreeSet}};
mod candidate;
static LIVE:AtomicUsize=AtomicUsize::new(0);
static PEAK:AtomicUsize=AtomicUsize::new(0);
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
fn add(n:usize){let v=LIVE.fetch_add(n,Relaxed)+n;PEAK.fetch_max(v,Relaxed);CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);}
struct A;unsafe impl GlobalAlloc for A{
 unsafe fn alloc(&self,l:Layout)->*mut u8{let p=System.alloc(l);if !p.is_null(){add(l.size());}p}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let p=System.realloc(p,l,n);if !p.is_null(){LIVE.fetch_sub(l.size(),Relaxed);add(n);}p}
}
#[global_allocator] static ALLOC:A=A;
fn old_names<'a>(paths:impl IntoIterator<Item=&'a str>)->BTreeSet<String>{
 let mut names=BTreeSet::new();for name in paths {names.insert(name.to_string());for parent in Path::new(name).ancestors().skip(1){for instruction in ["AGENTS.md","AGENTS.override.md"]{names.insert(parent.join(instruction).to_string_lossy().replace(std::path::MAIN_SEPARATOR,"/"));}}}names
}
type R=Result<(String,BTreeMap<String,String>,usize),String>;
mod before_revision;
mod after_revision;
fn physical(root:&Path,paths:&[String],opt:bool)->R {
    let refs:Vec<_>=paths.iter().map(String::as_str).collect();
    if opt {
        after_revision::PROBES.store(0,Relaxed);
        after_revision::revision(root,&refs,"fixture",&[]).map(|(h,i)|(h,i,after_revision::PROBES.load(Relaxed))).map_err(|e|e.to_string())
    } else {
        before_revision::PROBES.store(0,Relaxed);
        before_revision::revision(root,&refs,"fixture",&[]).map(|(h,i)|(h,i,before_revision::PROBES.load(Relaxed))).map_err(|e|e.to_string())
    }
}
fn clock()->u64{unsafe{let mut ts:libc::timespec=std::mem::zeroed();assert_eq!(libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut ts),0);ts.tv_sec as u64*1_000_000_000+ts.tv_nsec as u64}}
fn measure<T>(f:impl Fn()->T,reps:usize)->(usize,usize,usize,u64,u64){
 let base=LIVE.load(Relaxed);PEAK.store(base,Relaxed);CALLS.store(0,Relaxed);BYTES.store(0,Relaxed);drop(black_box(f()));
 let alloc=CALLS.load(Relaxed);let bytes=BYTES.load(Relaxed);let peak=PEAK.load(Relaxed)-base;
 let mut times=Vec::with_capacity(reps);for _ in 0..reps{let t=clock();drop(black_box(f()));times.push(clock()-t);}times.sort_unstable();(alloc,bytes,peak,times[reps/2],times[(reps*95/100).min(reps-1)])
}
fn printrow(name:&str,a:(usize,usize,usize,u64,u64),b:(usize,usize,usize,u64,u64)){println!("{name},{},{},{},{},{},{},{},{},{},{}",a.0,a.1,a.2,a.3,a.4,b.0,b.1,b.2,b.3,b.4);}
fn main(){
 let root=PathBuf::from(std::env::args().nth(1).expect("owned new fixture directory"));fs::create_dir(&root).unwrap();
 for i in 0..512{let names:Vec<_>=(0..1+i%65).map(|j|format!("dir{}/sub{}/fixture{}.txt",j%7,i%5,j)).chain(["a//b/./file","a/b/file","a/../b/file","a\\b/file","/absolute/path","", "🧪/fixture"].iter().map(|s|s.to_string())).collect();assert_eq!(old_names(names.iter().map(String::as_str)),candidate::observation_names(names.iter().map(String::as_str)));}
 let paths:Vec<_>=(0..384).map(|i|format!("src/owned{}/nested{}/file{i}.txt",i%8,i%4)).collect();
 for (i,p) in paths.iter().enumerate(){let f=root.join(p);fs::create_dir_all(f.parent().unwrap()).unwrap();fs::write(f,vec![(i%251) as u8;32+(i%97)*50]).unwrap();}
 for i in 0..8{fs::write(root.join(format!("src/owned{i}/AGENTS.md")),b"synthetic instructions").unwrap();}
 assert_eq!(physical(&root,&paths,false),physical(&root,&paths,true));
 let initial=physical(&root,&paths,false).unwrap();fs::write(root.join(&paths[5]),b"changed content").unwrap();let next=physical(&root,&paths,true).unwrap();assert_ne!(initial.0,next.0);assert_eq!(next,physical(&root,&paths,false).unwrap());
 fs::remove_file(root.join(&paths[7])).unwrap();assert_eq!(physical(&root,&paths,false),physical(&root,&paths,true));
 #[cfg(unix)] {std::os::unix::fs::symlink(root.join(&paths[5]),root.join(&paths[7])).unwrap();assert_eq!(physical(&root,&paths,false),Err("Redirected input".into()));assert_eq!(physical(&root,&paths,true),Err("Redirected input".into()));fs::remove_file(root.join(&paths[7])).unwrap();}
 fs::write(root.join(&paths[7]),b"restore").unwrap();
 let oversized=root.join("huge.bin");fs::write(&oversized,vec![0;2_097_153]).unwrap();let huge=vec!["huge.bin".to_string()];assert_eq!(physical(&root,&huge,false),physical(&root,&huge,true));assert_eq!(physical(&root,&huge,true),Err("Context input exceeds budget".into()));fs::remove_file(oversized).unwrap();
 let over_total:Vec<_>=(0..9).map(|i|format!("budget-{i}.bin")).collect();
 for name in &over_total{fs::write(root.join(name),vec![0;2_097_152]).unwrap();}
 assert_eq!(physical(&root,&over_total,false),Err("Component observation exceeds budget".into()));
 assert_eq!(physical(&root,&over_total,true),Err("Component observation exceeds budget".into()));
 for name in &over_total{fs::remove_file(root.join(name)).unwrap();}
 let nonfile=vec!["not-file".to_string()];fs::create_dir(root.join("not-file")).unwrap();
 assert_eq!(physical(&root,&nonfile,false),Err("Unsupported context input".into()));
 assert_eq!(physical(&root,&nonfile,true),Err("Unsupported context input".into()));
 fs::remove_dir(root.join("not-file")).unwrap();

 println!("shape,old_calls,old_bytes,old_peak,old_p50_ns,old_p95_ns,new_calls,new_bytes,new_peak,new_p50_ns,new_p95_ns");
 let unique:Vec<_>=(0..384).map(|i|format!("root{i}/nested{i}/file.txt")).collect();
 for (name,p) in [("shared_names",&paths),("unique_names",&unique)]{let a=measure(||old_names(p.iter().map(String::as_str)),500);let b=measure(||candidate::observation_names(p.iter().map(String::as_str)),500);printrow(name,a,b);}
 let a=measure(||physical(&root,&paths,false),41);let b=measure(||physical(&root,&paths,true),41);printrow("physical384",a,b);
 // One early capped-large file exercises retained-buffer adverse shape.
 fs::write(root.join(&paths[0]),vec![3;2_097_152]).unwrap();assert_eq!(physical(&root,&paths,false),physical(&root,&paths,true));
 let a=measure(||physical(&root,&paths,false),31);let b=measure(||physical(&root,&paths,true),31);printrow("physical384_large",a,b);
 fs::remove_dir_all(&root).unwrap();
}
