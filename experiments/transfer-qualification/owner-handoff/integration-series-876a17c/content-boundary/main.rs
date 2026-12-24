#![allow(dead_code)]
mod before;mod after;mod windows;mod store;mod host;mod local_files;mod keywords;mod framed_session;
mod live{#[derive(serde::Serialize)] pub enum Preference{Disabled}}
use rusqlite::{Connection,Row,OptionalExtension,params,ffi};
use serde::{Serialize,Deserialize,de::DeserializeOwned};
use serde_json::{json,Value as Json};
use std::{path::{Path,Component},fs::{self,File},io::{self,Read},time::{Instant,Duration},sync::{Arc,atomic::{AtomicU64,AtomicUsize,AtomicBool,Ordering}},alloc::{GlobalAlloc,Layout,System}};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
const PREVIEW_TIMEOUT:Duration=Duration::from_secs(12);
include!("common.rs");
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
fn db(path:&Path,root:&Path,n:i64,other:i64,first_other:bool,dirs:i64,legacy:bool)->Result<Connection>{
    assert!(!path.exists());
    let mut db=Connection::open(path)?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-8192; PRAGMA temp_store=1; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;")?;
    let tx=db.transaction()?;
    let (volume,id)=windows::physical_file_id(host::object_identity(host::scope(root)?.index_handle()?)?);
    tx.execute("INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,?1,?2,?3,3,?4,?5,0,'complete',1000,0,500000)",params![root.to_str().unwrap(),volume,id,n,dirs])?;
    tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES (1,1,'','ROOT')",[])?;
    if dirs>1 {
        tx.execute("WITH RECURSIVE d(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM d WHERE i<?1)
          INSERT INTO directory(id,scope,relative,path_key,files,logical) SELECT i,1,printf('generated-%05d',i),printf('ROOT\\%05d',i),i%250,i*1000 FROM d",[dirs])?;
    }
    let offset=if first_other {other}else{0};
    if n>0 {
        tx.execute("WITH RECURSIVE seq(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<?1)
          INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id)
          SELECT (i+?3)*1000,1,1+i%?2,printf('file%07d',i),printf('FILE%07d',i),CASE i%20 WHEN 0 THEN 'TXT' WHEN 1 THEN 'MD' ELSE 'PNG' END,
          i%101=0,CASE WHEN i%11=0 THEN NULL ELSE i%50000 END,i,i,32,printf('%032x',i) FROM seq",params![n,dirs,offset])?;
    }
    if other>0{
        tx.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(2,'other-scope',1,?1,1,0,'complete',0,0,0)",[other])?;
        tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(1000001,2,'other','OTHER')",[])?;
        let offset_other=if first_other{0}else{n};
        tx.execute("WITH RECURSIVE seq(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<?1)
          INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,attributes) SELECT (i+?2)*1000,2,1000001,printf('other%d',i),printf('OTHER%d',i),'TXT',0,i,0 FROM seq",params![other,offset_other])?;
    }
    if !legacy{tx.execute_batch("CREATE INDEX entry_parent_extension ON entry(scope,parent,extension); CREATE INDEX entry_directory_parent ON entry(parent);")?;}
    tx.commit()?;
    Ok(db)
}
fn wire(db:&Connection)->Result<Vec<u8>>{
    let s=load_scope(db,1)?;
    Ok(serde_json::to_vec(&json!({"query_id":991,"scope":s.id,"generation":s.generation,"root":s.root,"scanned_utc_ms":s.scanned_utc_ms,"terms":["reflex"]}))?)
}
fn sample_rows(db:&Connection,candidate:bool)->Result<Vec<(Entry,String)>>{
    let scope=load_scope(db,1)?;
    if candidate{after::sample(db,&scope)}else{before::sample(db,&scope)}
}
fn compare_samples(db:&Connection)->Result<usize>{
    let a=sample_rows(db,false)?;let b=sample_rows(db,true)?;
    assert_eq!(serde_json::to_value(&a)?,serde_json::to_value(&b)?);
    let mut stmt=db.prepare("SELECT e.id FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope WHERE e.scope=1 AND NOT e.is_directory AND e.extension IN ('TXT','MD')")?;
    let mut ids=stmt.query_map([],|r|r.get::<_,i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;ids.sort_unstable();ids.truncate(17);
    assert_eq!(ids,a.iter().map(|(e,_)|e.id).collect::<Vec<_>>());Ok(a.len())
}
fn call(db:&mut Connection,candidate:bool)->Result<Json>{
    let request=wire(db)?;
    let cancel=Arc::new(AtomicBool::new(false));let end=Instant::now()+Duration::from_secs(30);
    if candidate{after::query(db,&request,cancel,end)}else{before::query(db,&request,cancel,end)}
}
fn compare(db:&mut Connection)->Result<Json>{
    let start=host::counts();let a=call(db,false)?;let mid=host::counts();let b=call(db,true)?;let end=host::counts();
    assert_eq!(a,b,"complete content response");
    for i in 0..7{assert_eq!(mid[i]-start[i],end[i]-mid[i],"physical witness {i}")}
    Ok(a)
}
fn materialize(db:&Connection,root:&Path)->Result<Vec<(i64,String)>>{
    let selected=sample_rows(db,false)?;
    let mut result=Vec::new();
    for (i,(entry,_)) in selected.iter().enumerate(){
        let name=format!("actual-{}.txt",entry.id);let path=root.join(&name);
        fs::write(&path,format!("reflex reflex fixture text {i}\n"))?;
        let file=File::open(&path)?;
        let observed=host::observe_handle(name.clone(),&file)?;let (_,id)=windows::physical_file_id(host::object_identity(&file)?);
        db.execute("UPDATE entry SET parent=1,name=?1,name_key=?2,size=?3,created=?4,modified=?5,attributes=?6,file_id=?7 WHERE id=?8",
            params![name,name.to_ascii_uppercase(),observed.size,observed.created,observed.modified,observed.attributes,id,entry.id])?;
        result.push((entry.id,name));
    }
    Ok(result)
}
fn adversarial(folder:&Path,root:&Path)->Result<usize>{
    let mut checks=0;
    for n in [0,1,16,17,100,4096,8192,8300] {for other in [0,64]{for legacy in [true,false]{
        let db=db(&folder.join(format!("case-{n}-{other}-{legacy}.sqlite")),root,n,other,false,4,legacy)?;
        compare_samples(&db)?;checks+=1;
        db.execute("UPDATE entry SET extension='TXT' WHERE scope=1",[])?;
        compare_samples(&db)?;checks+=1;
        db.execute("UPDATE entry SET extension='PNG' WHERE scope=1 AND id<8200000",[])?;
        compare_samples(&db)?;checks+=1;
        if other>0 {
            db.execute("INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,attributes) VALUES(1,1,1000001,'cross','CROSS','TXT',0,1,0)",[])?;
            compare_samples(&db)?;checks+=1;
        }
        db.pragma_update(None,"foreign_keys",false)?;
        db.execute("INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,attributes) VALUES(2,1,909999,'orphan','ORPHAN','TXT',0,1,0)",[])?;
        compare_samples(&db)?;checks+=1;
    }}}
    Ok(checks)
}
fn physical_cases(folder:&Path)->Result<()>{
    let root=folder.join("physical");fs::create_dir(&root)?;
    let path=folder.join("physical.sqlite");let mut db=db(&path,&root,8300,0,false,1,false)?;
    db.execute("UPDATE entry SET extension='TXT' WHERE scope=1",[])?;
    let records=materialize(&db,&root)?;assert_eq!(records.len(),17);
    let original=compare(&mut db)?;assert_eq!(original["sampled"],16);assert_eq!(original["verified"],16);assert_eq!(original["matches"].as_array().unwrap().len(),16);
    assert_eq!(original["truncated"],true);
    // Actual malformed content, oversize, replaced, symlink, hard-link,
    // removed, wrong identity, and metadata modification in first 16.
    let p=|i:usize|root.join(&records[i].1);
    fs::write(p(1),[0xff,0xff])?;
    let f=File::open(p(1))?;let m=host::observe_handle(String::new(),&f)?;
    db.execute("UPDATE entry SET size=?1,created=?2,modified=?3 WHERE id=?4",params![m.size,m.created,m.modified,records[1].0])?;
    fs::write(p(2),vec![b'a';65537])?;let f=File::open(p(2))?;let m=host::observe_handle(String::new(),&f)?;
    db.execute("UPDATE entry SET size=?1,created=?2,modified=?3 WHERE id=?4",params![m.size,m.created,m.modified,records[2].0])?;
    fs::rename(p(3),root.join("old-replaced.txt"))?;fs::write(p(3),b"reflex replacement")?;
    fs::rename(p(4),root.join("old-symlink.txt"))?;std::os::unix::fs::symlink(p(0),p(4))?;
    fs::hard_link(p(5),root.join("alias.txt"))?;
    fs::remove_file(p(6))?;
    db.execute("UPDATE entry SET file_id=?1 WHERE id=?2",params!["0".repeat(32),records[7].0])?;
    fs::write(p(8),b"reflex changed size and metadata")?;
    let observed=compare(&mut db)?;assert_eq!(observed["sampled"],16);assert_eq!(observed["verified"],8);
    let ids=observed["matches"].as_array().unwrap().iter().map(|v|v["entry"]["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let expect=records.iter().take(16).enumerate().filter(|(i,_)|*i==0||*i>=9).map(|(_,x)|x.0).collect::<Vec<_>>();assert_eq!(ids,expect);
    assert_eq!(observed["truncated"],true);
    for candidate in [false,true]{
        let request=wire(&db)?;
        let stop=Arc::new(AtomicBool::new(true));let before_counts=host::counts();
        let reply=if candidate{after::query(&mut db,&request,stop,Instant::now()+Duration::from_secs(3))}else{before::query(&mut db,&request,stop,Instant::now()+Duration::from_secs(3))};
        assert!(reply.is_err());assert!(db.is_autocommit());let after_counts=host::counts();assert_eq!(before_counts[6],after_counts[6]);
        let request=wire(&db)?;
        let reply=if candidate{after::query(&mut db,&request,Arc::new(AtomicBool::new(false)),Instant::now())}else{before::query(&mut db,&request,Arc::new(AtomicBool::new(false)),Instant::now())};
        assert!(reply.is_err());assert!(db.is_autocommit());
        *host::WRITER.lock().unwrap()=Some(path.clone());host::CHANGE_GENERATION.store(true,Ordering::Relaxed);
        assert!(call(&mut db,candidate).is_err());assert!(!host::CHANGE_GENERATION.load(Ordering::Relaxed));assert!(db.is_autocommit());assert_eq!(call(&mut db,candidate)?["verified"],8);
    }
    fs::rename(&root,folder.join("retired-physical"))?;fs::create_dir(&root)?;
    for candidate in [false,true] {let pre=host::counts();assert!(call(&mut db,candidate).is_err());let post=host::counts();assert_eq!(pre[6],post[6]);}
    Ok(())
}
fn cpu_now()->u64{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u64)*1_000_000_000+ts.tv_nsec as u64}
fn cache(db:&Connection,op:i32)->i32{let mut cur=0;let mut hi=0;assert_eq!(unsafe{ffi::sqlite3_db_status(db.handle(),op,&mut cur,&mut hi,1)},ffi::SQLITE_OK);cur}
#[derive(Clone,Copy)] struct Sample{wall:f64,cpu:f64,allocs:u64,bytes:u64,peak:usize,sqlite_peak:i64,hits:i32,misses:i32,witness:[u64;7]}
fn sample(db:&mut Connection,candidate:bool)->Result<Sample>{
    let base=LIVE.load(Ordering::Relaxed);PEAK.store(base,Ordering::Relaxed);
    let a=ALLOCS.load(Ordering::Relaxed);let b=BYTES.load(Ordering::Relaxed);let witness=host::counts();
    cache(db,ffi::SQLITE_DBSTATUS_CACHE_HIT);cache(db,ffi::SQLITE_DBSTATUS_CACHE_MISS);
    let used=unsafe{ffi::sqlite3_memory_used()};unsafe{ffi::sqlite3_memory_highwater(1)};
    let start=Instant::now();let cpu=cpu_now();std::hint::black_box(call(db,candidate)?);
    Ok(Sample{wall:start.elapsed().as_secs_f64()*1000.,cpu:(cpu_now()-cpu)as f64/1e6,
        allocs:ALLOCS.load(Ordering::Relaxed)-a,bytes:BYTES.load(Ordering::Relaxed)-b,peak:PEAK.load(Ordering::Relaxed)-base,
        sqlite_peak:unsafe{ffi::sqlite3_memory_highwater(0)}-used,hits:cache(db,ffi::SQLITE_DBSTATUS_CACHE_HIT),misses:cache(db,ffi::SQLITE_DBSTATUS_CACHE_MISS),
        witness:std::array::from_fn(|i|host::counts()[i]-witness[i])})
}
fn report(samples:&[Sample])->Json{
    let stat=|f:fn(&Sample)->f64|{let mut v:Vec<_>=samples.iter().map(f).collect();v.sort_by(f64::total_cmp);json!({"p50":v[(v.len()-1)/2],"p95":v[((v.len()*95).div_ceil(100)-1).min(v.len()-1)]})};
    json!({"wall_ms":stat(|s|s.wall),"thread_cpu_ms":stat(|s|s.cpu),"heap_peak_delta_bytes":stat(|s|s.peak as f64),"allocations":stat(|s|s.allocs as f64),"allocated_bytes":stat(|s|s.bytes as f64),"sqlite_peak_delta_bytes":stat(|s|s.sqlite_peak as f64),"cache_hits":stat(|s|s.hits as f64),"cache_misses":stat(|s|s.misses as f64),"host_witness_per_run":samples[0].witness})
}
fn hooks(db:&mut Connection,candidate:bool)->Result<u64>{
    let n=Arc::new(AtomicU64::new(0));let count=Arc::clone(&n);let cb=move||{count.fetch_add(1,Ordering::Relaxed);false};
    store::interruptible(db,cb,|db|{sample_rows(db,candidate)?;Ok(())})?;
    Ok(n.load(Ordering::Relaxed))
}
fn bench(db:&mut Connection,rounds:usize)->Result<Json>{
    compare_samples(db)?;let matched=compare(db)?;
    sample(db,false)?;sample(db,true)?;let mut va=Vec::new();let mut vb=Vec::new();
    for i in 0..rounds {
        if i%2==0{va.push(sample(db,false)?);vb.push(sample(db,true)?)}else{vb.push(sample(db,true)?);va.push(sample(db,false)?)}
    }
    assert!(va.iter().chain(&vb).all(|s|s.witness==va[0].witness));
    Ok(json!({"rounds":rounds,"sampled":matched["sampled"],"verified":matched["verified"],"matches":matched["matches"].as_array().unwrap().len(),"truncated":matched["truncated"],"before":report(&va),"after":report(&vb),"sample_vm_1k_hooks_before":hooks(db,false)?,"sample_vm_1k_hooks_after":hooks(db,true)?}))
}

fn main()->Result<()>{
    let folder=std::env::args().nth(1).expect("new owned folder");
    let folder=Path::new(&folder);fs::create_dir(folder)?;
    let root=folder.join("physical");fs::create_dir(&root)?;
    let mut index=db(&folder.join("boundary.sqlite"),&root,8300,0,false,1,false)?;
    index.execute("UPDATE entry SET extension='TXT' WHERE scope=1",[])?;
    let records=materialize(&index,&root)?;assert_eq!(records.len(),17);
    let sample=sample_rows(&index,false)?;
    let candidate=sample_rows(&index,true)?;
    let ids:Vec<_>=sample.iter().map(|(entry,_)|entry.id).collect();
    assert_eq!(ids,candidate.iter().map(|(entry,_)|entry.id).collect::<Vec<_>>());
    assert_eq!(ids,records.iter().map(|r|r.0).collect::<Vec<_>>());
    let mut output=Vec::new();
    for index_of_match in [16_usize,15]{
        for (i,(id,name)) in records.iter().enumerate(){
            let path=root.join(name);
            if i==index_of_match {fs::write(&path,b"reflex distinctive marker")?;}else{fs::write(&path,b"ordinary fixture text")?;}
            let f=File::open(&path)?;
            let m=host::observe_handle(name.clone(),&f)?;
            let (_,physical_id)=windows::physical_file_id(host::object_identity(&f)?);
            index.execute("UPDATE entry SET size=?1,created=?2,modified=?3,attributes=?4,file_id=?5 WHERE id=?6",params![m.size,m.created,m.modified,m.attributes,physical_id,id])?;
        }
        let independent = fs::read_to_string(root.join(&records[index_of_match].1))?;
        assert!(independent.contains("reflex"));
        for (i,(_,name)) in records.iter().enumerate() {if i!=index_of_match {assert!(!fs::read_to_string(root.join(name))?.contains("reflex"));}}
        let preceding=host::counts();
        let reply=compare(&mut index)?;
        let after=host::counts();
        assert_eq!(reply["sampled"],16);assert_eq!(reply["verified"],16);assert_eq!(reply["truncated"],true);
        let matches=reply["matches"].as_array().unwrap().iter().map(|v|v["entry"]["id"].as_i64().unwrap()).collect::<Vec<_>>();
        let expected=if index_of_match==16 {vec![]} else {vec![records[15].0]};
        assert_eq!(matches,expected);
        output.push(json!({"only_matching_eligible_ordinal":index_of_match+1,"sampled":reply["sampled"],"verified":reply["verified"],"truncated":reply["truncated"],"matches":matches,"matching_entry_id":records[index_of_match].0,"physical_witness_counts_both":(0..7).map(|i|after[i]-preceding[i]).collect::<Vec<_>>(),"independent_read_confirmed":true}));
    }
    println!("{}",serde_json::to_string_pretty(&json!({"actual_eligible_ids":ids,"cases":output,"source":"previous exact source fixture; POSIX handle witness; no Windows claim"}))?);
    Ok(())
}
