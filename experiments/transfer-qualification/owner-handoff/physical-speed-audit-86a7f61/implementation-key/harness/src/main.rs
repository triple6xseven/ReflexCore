use std::{alloc::{GlobalAlloc, Layout,System}, sync::atomic::{AtomicUsize, Ordering::Relaxed}, time::Instant};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
struct Count;
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count{
 unsafe fn alloc(&self,l:Layout)->*mut u8{CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(l.size(),Relaxed);System.alloc(l)}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);System.realloc(p,l,n)}
}
#[global_allocator] static ALLOC:Count=Count;
include!("normalize.rs");
#[path="valid/src/skill_registry/before.rs"] mod before;
#[path="valid/src/skill_registry/after.rs"] mod after;
#[path="missing/src/skill_registry/before.rs"] mod missing_before;
#[path="missing/src/skill_registry/after.rs"] mod missing_after;
#[path="modified/src/skill_registry/before.rs"] mod modified_before;
#[path="modified/src/skill_registry/after.rs"] mod modified_after;
#[path="crlf/src/skill_registry/before.rs"] mod crlf_before;
#[path="crlf/src/skill_registry/after.rs"] mod crlf_after;
fn measure(f:fn()->Result<String>, repeats:usize) -> [u64;3]{
 let (a,b)=(CALLS.load(Relaxed),BYTES.load(Relaxed));
 let start=Instant::now();
 for _ in 0..repeats {std::hint::black_box(f().unwrap());}
 [start.elapsed().as_nanos() as u64,(CALLS.load(Relaxed)-a) as u64,(BYTES.load(Relaxed)-b) as u64]
}
fn main(){
 let mode=std::env::args().nth(1);
 if let Some(first @ ("cold-before"|"cold-after"))=mode.as_deref() {
     let (a,b)=if first=="cold-before"{(measure(before::key,1),measure(after::key,1))}
                else{let b=measure(after::key,1);(measure(before::key,1),b)};
     println!("cold,{first},{},{},{},{},{},{}",a[0],b[0],a[1],b[1],a[2],b[2]);
     return;
 }
 if mode.as_deref()==Some("concurrent") {
     let key=before::key().unwrap();
     let barrier=std::sync::Barrier::new(16);
     std::thread::scope(|s| {for _ in 0..16 {let key=&key;let barrier=&barrier;s.spawn(move||{
         barrier.wait();
         assert_eq!(&after::key().unwrap(),key);
         assert_eq!(missing_after::key().unwrap_err().to_string(),"Fixture implementation boundary is missing");
     });}});
     println!("# 16 concurrent first accesses agree for both success and failure");
     return;
 }
 let cold_before=measure(before::key,1);
 let cold_after=measure(after::key,1);
 let key=before::key().unwrap();
 assert_eq!(key.len(),64);
 assert_eq!(key,after::key().unwrap());
 for _ in 0..32 {assert_eq!(key,after::key().unwrap());}
 let modified=modified_before::key().unwrap();
 assert_ne!(modified,key);
 assert_eq!(modified,modified_after::key().unwrap());
 assert_eq!(key,crlf_before::key().unwrap());
 assert_eq!(key,crlf_after::key().unwrap());
 assert_eq!(missing_before::key().unwrap_err().to_string(),"Fixture implementation boundary is missing");
 for _ in 0..8 {assert_eq!(missing_after::key().unwrap_err().to_string(),"Fixture implementation boundary is missing");}
 // Verify all concurrent reads of a cached success and failure agree.
 std::thread::scope(|s| {for _ in 0..16 {let key=&key;s.spawn(move||{
     assert_eq!(&after::key().unwrap(),key);
     assert_eq!(missing_after::key().unwrap_err().to_string(),"Fixture implementation boundary is missing");
 });}});
 println!("# digest {key}");
 println!("calls,kind,old_elapsed_ns,new_elapsed_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes");
 println!("1,cold,{},{},{},{},{},{}",cold_before[0],cold_after[0],cold_before[1],cold_after[1],cold_before[2],cold_after[2]);
 for repeats in [1,8,64] {
    let (mut old,mut new)=(Vec::new(),Vec::new());
    for i in 0..65 {
      if i%2==0{old.push(measure(before::key,repeats));new.push(measure(after::key,repeats));}
      else{new.push(measure(after::key,repeats));old.push(measure(before::key,repeats));}
    }
    assert!(old.iter().all(|r|r[1]>2*repeats as u64));
    assert!(new.iter().all(|r|r[1]==repeats as u64));
    print!("{repeats},warm");
    for k in 0..3{old.sort_by_key(|r|r[k]);new.sort_by_key(|r|r[k]);print!(",{},{}",old[32][k],new[32][k]);}
    println!();
 }
 println!("# 16 warm concurrent threads agree, repeated results stable, missing section error preserved; changed embedded source invalidates the key, CRLF remains equivalent");
}
