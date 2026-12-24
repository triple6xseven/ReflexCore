#![allow(dead_code)]
mod before;mod after;mod windows;mod store;mod host;
mod local_files{pub(crate) use crate::host::{Directory,object_identity};}
mod live{#[derive(serde::Serialize)] pub enum Preference{Disabled}}
use rusqlite::{Connection,Row,OptionalExtension,params,ffi};
use serde::Serialize;
use serde_json::{json,Value as Json};
use std::{path::Path,fs,time::{Instant,Duration},sync::{Arc,atomic::{AtomicU64,AtomicUsize,Ordering}},alloc::{GlobalAlloc,Layout,System}};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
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
fn db(path:&Path,root:&Path,n:i64,other:i64,dirs:i64,legacy:bool)->Result<Connection>{
    assert!(!path.exists());
    let mut db=Connection::open(path)?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-8192; PRAGMA temp_store=1; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;")?;
    let tx=db.transaction()?;
    let (volume,id)=windows::physical_file_id(host::object_identity(host::scope(root)?.index_handle()?)?);
    tx.execute("INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical,previous_logical) VALUES(1,?1,?2,?3,3,?4,?5,0,'complete',1000,0,500000,490000)",params![root.to_str().unwrap(),volume,id,n,dirs])?;
    tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES (1,1,'','ROOT')",[])?;
    if dirs>1 {
        tx.execute("WITH RECURSIVE d(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM d WHERE i<?1)
          INSERT INTO directory(id,scope,relative,path_key,files,logical) SELECT i,1,printf('generated\\project-%05d',i),printf('ROOT\\%05d',i),i%250,i*1000 FROM d",[dirs])?;
    }
    if n>0 {
        tx.execute("WITH RECURSIVE seq(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<?1)
          INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id)
          SELECT i,1,1+i%?2,printf('file%07d',i),printf('FILE%07d',i),CASE i%3 WHEN 0 THEN 'TXT' WHEN 1 THEN 'LOG' ELSE 'MD' END,
          i%101=0,CASE WHEN i%11=0 THEN NULL ELSE i%50000 END,
          CASE WHEN i%13=0 THEN NULL ELSE (i*37)%140000 END,CASE WHEN i%9=0 THEN NULL ELSE (i*19)%120000 END,32,printf('%032x',i) FROM seq",params![n,dirs])?;
    }
    if other>0{
        tx.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(2,'other-scope',1,?1,1,0,'complete',0,0,0)",[other])?;
        tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(1000001,2,'other','OTHER')",[])?;
        tx.execute("WITH RECURSIVE seq(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<?1)
          INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes) SELECT 2,1000001,printf('other%d',i),printf('OTHER%d',i),'TXT',0,i,0 FROM seq",[other])?;
    }
    if !legacy{tx.execute_batch("CREATE INDEX entry_parent_extension ON entry(scope,parent,extension); CREATE INDEX entry_directory_parent ON entry(parent);")?;}
    tx.commit()?;
    Ok(db)
}
fn call(db:&mut Connection,candidate:bool)->Result<Json>{
    if candidate{after::invoke(db,1,||false)}else{before::invoke(db,1,||false)}
}
fn compare(db:&mut Connection)->Result<()>{
    let l=call(db,false);let r=call(db,true);
    match (l,r){
        (Ok(a),Ok(b))=>assert_eq!(a,b,"complete storage response"),
        (Err(a),Err(b))=>assert_eq!(a.to_string(),b.to_string()),
        (a,b)=>panic!("different error status: {a:?} {b:?}"),
    }
    Ok(())
}
fn independent(db:&Connection,reply:&Json)->Result<()>{
    for (field,key) in [("largest_files","size"),("recently_created","created"),("recently_modified","modified")]{
        // Materialize the scoped joined row set and sort separately in Rust.
        let mut stmt=db.prepare(&format!("SELECT e.id,e.{key} FROM entry e JOIN directory d ON d.id=e.parent AND d.scope=e.scope WHERE e.scope=1 AND NOT e.is_directory"))?;
        let mut rows=stmt.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.sort_by_key(|&(id,v)|(std::cmp::Reverse(v),id));
        let expected=rows.into_iter().take(20).map(|(id,_)|id).collect::<Vec<_>>();
        let got=reply[field].as_array().unwrap().iter().map(|r|r["id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!(expected,got,"independent {field}");
    }
    Ok(())
}
fn adversarial(folder:&Path,root:&Path)->Result<usize>{
    let mut scenarios=0;
    for n in [0,1,19,20,21,64] {for other in [0,64]{for legacy in [false,true]{
        let mut db=db(&folder.join(format!("case-{n}-{other}-{legacy}.sqlite")),root,n,other,4,legacy)?;
        compare(&mut db)?;let response=call(&mut db,false)?;independent(&db,&response)?;scenarios+=1;
        db.execute("UPDATE entry SET created=NULL,modified=7 WHERE scope=1",[])?;
        compare(&mut db)?;let response=call(&mut db,true)?;independent(&db,&response)?;scenarios+=1;
        if other>0{
            // Valid individual FK references but incompatible parent scope.
            db.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes,created,modified) VALUES(1,1000001,'cross','CROSS','TXT',0,100000000,0,999,999)",[])?;
            compare(&mut db)?;let response=call(&mut db,true)?;independent(&db,&response)?;scenarios+=1;
        }
        // Old damaged index: missing parent without a corresponding row.
        db.pragma_update(None,"foreign_keys",false)?;
        db.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes,created,modified) VALUES(1,909999,'orphan','ORPHAN','TXT',0,99999999,0,9999,9999)",[])?;
        compare(&mut db)?;let response=call(&mut db,true)?;independent(&db,&response)?;scenarios+=1;
        db.execute("UPDATE entry SET modified='noninteger' WHERE id=1 AND scope=1",[])?;
        compare(&mut db)?;scenarios+=1;
    }}}
    Ok(scenarios)
}
fn snapshot(db:&mut Connection,path:&Path)->Result<()>{
    for candidate in [false,true] {
        let old=call(db,candidate)?;
        let generation=old["generation"].as_i64().unwrap();
        *host::WRITER.lock().unwrap()=Some(path.to_owned());
        host::WRITE_ON_CAPACITY.store(true,Ordering::Release);
        let response=call(db,candidate)?;
        assert_eq!(old,response);
        let fresh=call(db,candidate)?;
        assert_eq!(fresh["generation"],generation+1);
        assert_eq!(fresh["recently_modified"][0]["id"],1);
    }
    Ok(())
}
fn cancel(db:&mut Connection)->Result<()>{
    for candidate in [false,true] {
        let checks=Arc::new(AtomicU64::new(0));let count=Arc::clone(&checks);
        let cb=move||count.fetch_add(1,Ordering::Relaxed)>=3;
        let r=if candidate{after::invoke(db,1,cb)}else{before::invoke(db,1,cb)};
        assert!(r.is_err());assert!(db.is_autocommit());
        assert_eq!(call(db,candidate)?["scope"],1);
    }
    Ok(())
}
fn replaced_root(folder:&Path)->Result<()>{
    let root=folder.join("replace-root");fs::create_dir(&root)?;
    let mut index=db(&folder.join("root-replace.sqlite"),&root,64,0,4,false)?;
    compare(&mut index)?;
    fs::rename(&root,folder.join("retired-root"))?;fs::create_dir(&root)?;
    let before=host::counts();
    for candidate in [false,true]{
        let r=call(&mut index,candidate)?;
        assert!(r["volume_total_bytes"].is_null()&&r["volume_free_bytes"].is_null());
        assert_ne!(r["recently_created"].as_array().unwrap().len(),0);
    }
    let after=host::counts();assert_eq!([after[0]-before[0],after[1]-before[1],after[2]-before[2]],[2,2,0]);
    Ok(())
}
fn cpu_now()->u64{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u64)*1_000_000_000+ts.tv_nsec as u64}
fn cache(db:&Connection,op:i32)->i32{let mut cur=0;let mut hi=0;assert_eq!(unsafe{ffi::sqlite3_db_status(db.handle(),op,&mut cur,&mut hi,1)},ffi::SQLITE_OK);cur}
#[derive(Clone,Copy)] struct Sample{wall:f64,cpu:f64,allocs:u64,bytes:u64,peak:usize,sqlite_peak:i64,hits:i32,misses:i32,witness:[u64;3]}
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
    if candidate{after::invoke(db,1,cb)?;}else{before::invoke(db,1,cb)?;}
    Ok(n.load(Ordering::Relaxed))
}
fn bench(db:&mut Connection,rounds:usize)->Result<Json>{
    compare(db)?;sample(db,false)?;sample(db,true)?;
    let mut va=Vec::new();let mut vb=Vec::new();
    for i in 0..rounds {
        if i%2==0{va.push(sample(db,false)?);vb.push(sample(db,true)?)}else{vb.push(sample(db,true)?);va.push(sample(db,false)?)}
    }
    assert!(va.iter().chain(&vb).all(|s|s.witness==[1,1,1]));
    Ok(json!({"rounds":rounds,"before":report(&va),"after":report(&vb),"vm_1k_hooks_before":hooks(db,false)?,"vm_1k_hooks_after":hooks(db,true)?}))
}
fn main()->Result<()>{
    let mut args=std::env::args().skip(1);let dir=args.next().unwrap();let rounds=args.next().map(|x|x.parse().unwrap()).unwrap_or(11);
    let folder=Path::new(&dir);fs::create_dir_all(folder)?;let root=folder.join("source");fs::create_dir(&root)?;host::init_capacity(&root);
    let scenarios=adversarial(folder,&root)?;
    let mut checks=db(&folder.join("snapshot.sqlite"),&root,20_000,0,101,false)?;
    snapshot(&mut checks,&folder.join("snapshot.sqlite"))?;cancel(&mut checks)?;replaced_root(folder)?;
    eprintln!("qualification: {scenarios} complete paired scenarios; 2 WAL snapshots, 2 interrupt controls, root replacement both");
    if rounds==0 {return Ok(())}
    let n=995999;
    let mut single=db(&folder.join("single.sqlite"),&root,n,0,4001,false)?;
    let single_result=bench(&mut single,rounds)?;eprintln!("single: {single_result}");
    let mut multi=db(&folder.join("multi.sqlite"),&root,200000,200000,1000,false)?;
    let multi_result=bench(&mut multi,rounds)?;eprintln!("multi: {multi_result}");
    let output=json!({"single":{"rows":n,"dirs":4001,"result":single_result},"multi":{"selected_rows":200000,"other_rows":200000,"result":multi_result},"sqlite":rusqlite::version(),"paired_scenarios":scenarios,"wal_snapshot_controls":2,"interrupt_controls":2,"replaced_root_controls":2});
    fs::write(folder.join("result.json"),serde_json::to_string_pretty(&output)?)?;println!("{output}");Ok(())
}
