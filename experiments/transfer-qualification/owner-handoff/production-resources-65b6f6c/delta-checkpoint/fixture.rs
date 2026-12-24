#![allow(dead_code)]
mod before;mod after;mod local_files;mod windows;mod store;mod task_integrity;pub(crate) mod shelf;
mod batch{pub(crate) use crate::shelf;}
mod live {#[derive(serde::Serialize)] pub enum Preference{Disabled}}
use rusqlite::{Connection,Row,OptionalExtension,params,TransactionBehavior,ffi};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value as Json};
use std::{io::{self,Write},time::{Instant,SystemTime,UNIX_EPOCH,Duration},alloc::{GlobalAlloc,Layout,System},sync::atomic::{AtomicU64,AtomicUsize,Ordering},path::Path,fs};
use sha2::{Digest,Sha256};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
const MAX_PREVIEW_BYTES:usize=8*1024*1024;
const MAX_PAGE:u32=200;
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
fn db(path:&Path,n:i64)->Result<Connection>{
    assert!(!path.exists());
    let mut db=Connection::open(path)?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-8192; PRAGMA temp_store=1; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA recursive_triggers=OFF; PRAGMA secure_delete=ON;")?;
    let tx=db.transaction()?;
    tx.execute("INSERT INTO scope(id,root,root_volume,root_file,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'C:\\Fixture','aaaaaaaaaaaaaaaa','bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',1,?1,101,0,'complete',1000,0,500000)",[n])?;
    tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES (1,1,'','ROOT')",[])?;
    tx.execute("WITH RECURSIVE d(i) AS (SELECT 2 UNION ALL SELECT i+1 FROM d WHERE i<101)
       INSERT INTO directory(id,scope,relative,path_key) SELECT i,1,printf('generated\\project-%03d',i),printf('ROOT\\%03d',i) FROM d",[])?;
    tx.execute("WITH RECURSIVE n(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?1)
        INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id)
        SELECT i,1,1+i%101,printf('artifact-%06d-summary.json',i),printf('ARTIFACT-%06d-SUMMARY.JSON',i),'JSON',0,i%65536,
             1700000000000+i,1700000000200+i,32,printf('%032x',i) FROM n", [n])?;
    tx.commit()?;
    Ok(db)
}
fn call(db:&mut Connection,candidate:bool,action:&str,generation:i64,baseline:Option<&str>,name:Option<&str>)->Result<Json>{
    invoke(db,candidate, action,generation,baseline,name,Instant::now()+Duration::from_secs(30),||false)
}
fn invoke(db:&mut Connection,candidate:bool,action:&str,generation:i64,baseline:Option<&str>,name:Option<&str>,deadline:Instant,stop:impl FnMut()->bool+Send+'static)->Result<Json>{
    let body=json!({"scope":1,"generation":generation,"action":action,"baseline":baseline,"name":name});
    if candidate{after::invoke(db,body,deadline,stop)}else{before::invoke(db,body,deadline,stop)}
}
fn stored(db:&Connection)->Result<(Vec<u8>,Vec<u8>)>{
    Ok(db.query_row("SELECT document,digest FROM file_delta_checkpoint WHERE scope=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?)
}
fn stored_id(db:&Connection)->Result<String>{let (data,hash)=stored(db)?;assert_eq!(Sha256::digest(&data)[..],hash);let v:Json=serde_json::from_slice(&data)?;
    Ok(v["id"].as_str().unwrap().into())
}
fn canonical(db:&Connection)->Result<Json>{
    let (data,hash)=stored(db)?;assert_eq!(Sha256::digest(&data)[..],hash);
    let mut v:Json=serde_json::from_slice(&data)?;
    v["id"]="normalized".into();v["saved_utc_ms"]=0.into();Ok(v)
}
fn normalize(mut v:Json)->Json{if v["baseline"].is_object(){v["baseline"]["id"]="normalized".into();}v}
fn compare_two(a:&mut Connection,b:&mut Connection,kind:&str,generation:i64,name:Option<&str>)->Result<()>{
    let ia=stored_id(a).ok();let ib=stored_id(b).ok();
    let ida=if kind=="status"{None}else{ia.as_deref()};let idb=if kind=="status"{None}else{ib.as_deref()};
    assert_eq!(normalize(call(a,false,kind,generation,ida,name)?),normalize(call(b,true,kind,generation,idb,name)?),"response {kind}");
    if kind!="forget"{assert_eq!(canonical(a)?,canonical(b)?,"stored {kind}");}
    Ok(())
}
fn altered_document(a:&mut Connection,b:&mut Connection)->Result<()>{
    for (db,candidate) in [(a,false),(b,true)] {
        let baseline=stored_id(db)?;let prior=stored(db)?;
        db.create_scalar_function("fixture_sha",1,rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC|rusqlite::functions::FunctionFlags::SQLITE_INNOCUOUS,
            |ctx|Ok(Sha256::digest(ctx.get::<Vec<u8>>(0)?).to_vec()))?;
        db.execute_batch("CREATE TRIGGER coherent_substitution AFTER UPDATE ON file_delta_checkpoint BEGIN
          UPDATE file_delta_checkpoint SET
          document=CAST(json_set(CAST(NEW.document AS TEXT),'$.name','substituted') AS BLOB),
          digest=fixture_sha(CAST(json_set(CAST(NEW.document AS TEXT),'$.name','substituted') AS BLOB))
          WHERE scope=NEW.scope; END;")?;
        let r=call(db,candidate,"save",1,Some(&baseline),Some("operator-requested"));
        if candidate {
            assert!(r.is_err(),"exact readback should refuse substitution");
            assert_eq!(stored(db)?,prior,"rolled back old checkpoint");
        }else{
            assert_eq!(r?["baseline"]["name"],"substituted","old ID-only confirmation");
        }
        assert!(db.is_autocommit());
        db.execute_batch("DROP TRIGGER coherent_substitution;")?;
    }
    Ok(())
}
fn negative(db:&mut Connection,candidate:bool)->Result<()>{
    let id=stored_id(db)?;let prior=stored(db)?;
    assert!(call(db,candidate,"save",1,Some(&"f".repeat(56)),Some("wrong baseline")).is_err());
    assert_eq!(stored(db)?,prior);
    assert!(call(db,candidate,"save",2,Some(&id),Some("wrong generation")).is_err());
    db.execute("UPDATE scope SET root_file='cccccccccccccccccccccccccccccccc' WHERE id=1",[])?;
    assert!(call(db,candidate,"save",1,Some(&id),Some("wrong root")).is_err());
    db.execute("UPDATE scope SET root_file='bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb' WHERE id=1",[])?;
    let end=Instant::now();
    assert!(invoke(db,candidate,"save",1,Some(&id),Some("deadline"),end,move||Instant::now()>=end).is_err());
    assert!(db.is_autocommit());assert_eq!(stored(db)?,prior);
    let checks=std::sync::Arc::new(AtomicU64::new(0));let count=checks.clone();
    assert!(invoke(db,candidate,"save",1,Some(&id),Some("stop"),Instant::now()+Duration::from_secs(30),move||count.fetch_add(1,Ordering::Relaxed)>=1).is_err());
    assert!(db.is_autocommit());assert_eq!(stored(db)?,prior);
    db.execute("UPDATE file_delta_checkpoint SET digest=zeroblob(32)",[])?;
    assert!(call(db,candidate,"status",1,None,None).is_err());
    assert!(call(db,candidate,"save",1,Some(&id),Some("corrupt")).is_err());
    db.execute("UPDATE file_delta_checkpoint SET digest=?1 WHERE scope=1",[&prior.1])?;
    assert_eq!(stored(db)?,prior);
    Ok(())
}
fn oversize(db:&mut Connection,candidate:bool,n:i64)->Result<()>{
    let id=stored_id(db)?;let previous=stored(db)?;
    // Keep individual leaf names valid, total raw path budget below 4MiB,
    // serialized metadata above 4MiB. Exact refusal in both branches.
    db.execute("UPDATE scope SET generation=2,scanned_ms=2000 WHERE id=1",[])?;
    db.execute("UPDATE entry SET name=printf('wide-%06d-%s',id,?1) WHERE scope=1",[&"雪".repeat(38)])?;
    for (action,name) in [("compare",None),("save",Some("oversize"))]{
        let r=call(db,candidate,action,2,Some(&id),name);
        assert!(r.is_err(),"{action} with {n} wide entries");assert!(r.unwrap_err().to_string().contains("4 MiB"));
        assert_eq!(stored(db)?,previous);assert!(db.is_autocommit());
    }
    Ok(())
}
fn cpu_now()->u64{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u64)*1_000_000_000+ts.tv_nsec as u64}
fn cache(db:&Connection,op:i32)->i32{let mut cur=0;let mut hi=0;assert_eq!(unsafe{ffi::sqlite3_db_status(db.handle(),op,&mut cur,&mut hi,1)},ffi::SQLITE_OK);cur}
#[derive(Clone,Copy)] struct Sample{wall:f64,cpu:f64,allocs:u64,bytes:u64,peak:usize,sqlite_peak:i64,hits:i32,misses:i32}
fn sample(db:&mut Connection,candidate:bool,kind:&str,generation:i64)->Result<Sample>{
    let id=stored_id(db)?;
    let base=LIVE.load(Ordering::Relaxed);PEAK.store(base,Ordering::Relaxed);
    let a=ALLOCS.load(Ordering::Relaxed);let b=BYTES.load(Ordering::Relaxed);
    cache(db,ffi::SQLITE_DBSTATUS_CACHE_HIT);cache(db,ffi::SQLITE_DBSTATUS_CACHE_MISS);
    let used=unsafe{ffi::sqlite3_memory_used()};unsafe{ffi::sqlite3_memory_highwater(1)};
    let start=Instant::now();let cpu=cpu_now();
    let output=call(db,candidate,kind,generation,Some(&id),if kind=="save"{Some("Bench checkpoint")}else{None})?;
    std::hint::black_box(output);
    Ok(Sample{wall:start.elapsed().as_secs_f64()*1000.,cpu:(cpu_now()-cpu)as f64/1e6,
        allocs:ALLOCS.load(Ordering::Relaxed)-a,bytes:BYTES.load(Ordering::Relaxed)-b,peak:PEAK.load(Ordering::Relaxed)-base,
        sqlite_peak:unsafe{ffi::sqlite3_memory_highwater(0)}-used,hits:cache(db,ffi::SQLITE_DBSTATUS_CACHE_HIT),misses:cache(db,ffi::SQLITE_DBSTATUS_CACHE_MISS)})
}
fn report(samples:&[Sample])->Json{
    let stat=|f:fn(&Sample)->f64|{let mut v:Vec<_>=samples.iter().map(f).collect();v.sort_by(f64::total_cmp);json!({"p50":v[(v.len()-1)/2],"p95":v[((v.len()*95).div_ceil(100)-1).min(v.len()-1)]})};
    json!({"wall_ms":stat(|s|s.wall),"thread_cpu_ms":stat(|s|s.cpu),"heap_peak_delta_bytes":stat(|s|s.peak as f64),"allocations":stat(|s|s.allocs as f64),"allocated_bytes":stat(|s|s.bytes as f64),"sqlite_peak_delta_bytes":stat(|s|s.sqlite_peak as f64),"cache_hits":stat(|s|s.hits as f64),"cache_misses":stat(|s|s.misses as f64)})
}
fn bench(a:&mut Connection,b:&mut Connection,kind:&str,generation:i64,rounds:usize)->Result<Json>{
    sample(a,false,kind,generation)?;sample(b,true,kind,generation)?;
    let mut va=Vec::new();let mut vb=Vec::new();
    for i in 0..rounds {
        if i%2==0{va.push(sample(a,false,kind,generation)?);vb.push(sample(b,true,kind,generation)?)}
        else{vb.push(sample(b,true,kind,generation)?);va.push(sample(a,false,kind,generation)?)}
    }
    let ida=stored_id(a)?;let idb=stored_id(b)?;
    let output_a=if kind=="save"{call(a,false,"status",generation,None,None)?}else{call(a,false,kind,generation,Some(&ida),None)?};
    let output_b=if kind=="save"{call(b,true,"status",generation,None,None)?}else{call(b,true,kind,generation,Some(&idb),None)?};
    assert_eq!(normalize(output_a),normalize(output_b));assert_eq!(canonical(a)?,canonical(b)?);
    Ok(json!({"rounds":rounds,"checkpoint_bytes_before":stored(a)?.0.len(),"checkpoint_bytes_after":stored(b)?.0.len(),"before":report(&va),"after":report(&vb)}))
}
fn main()->Result<()>{
    let mut args=std::env::args().skip(1);let dir=args.next().unwrap();let rounds=args.next().map(|x|x.parse().unwrap()).unwrap_or(15);
    let folder=Path::new(&dir);fs::create_dir_all(folder)?;
    let mut a=db(&folder.join("small-a.sqlite"),1024)?;let mut b=db(&folder.join("small-b.sqlite"),1024)?;
    compare_two(&mut a,&mut b,"save",1,Some("initial"))?;
    compare_two(&mut a,&mut b,"status",1,None)?;
    compare_two(&mut a,&mut b,"save",1,Some("replacement"))?;
    negative(&mut a,false)?;negative(&mut b,true)?;
    altered_document(&mut a,&mut b)?;
    // Re-establish equal independent checkpoints following adversarial test.
    let ida=stored_id(&a)?;let idb=stored_id(&b)?;call(&mut a,false,"save",1,Some(&ida),Some("restored"))?;call(&mut b,true,"save",1,Some(&idb),Some("restored"))?;
    for db in [&mut a,&mut b]{db.execute("UPDATE scope SET generation=2,scanned_ms=2000 WHERE id=1",[])?;db.execute("UPDATE entry SET size=size+1,modified=modified+10 WHERE id%5=0",[])?;}
    compare_two(&mut a,&mut b,"compare",2,None)?;
    compare_two(&mut a,&mut b,"forget",2,None)?;
    for db in [&a,&b]{assert_eq!(db.query_row("SELECT count(*) FROM file_delta_checkpoint",[],|r|r.get::<_,i64>(0))?,0);}
    let n=20_000;
    let mut a=db(&folder.join("large-a.sqlite"),n)?;let mut b=db(&folder.join("large-b.sqlite"),n)?;
    compare_two(&mut a,&mut b,"save",1,Some("initial"))?;
    let mut evidence=serde_json::Map::new();
    if rounds>0{
        let r=bench(&mut a,&mut b,"save",1,rounds)?;eprintln!("replace: {r}");evidence.insert("replace".into(),r);
        for db in [&mut a,&mut b]{db.execute("UPDATE scope SET generation=2,scanned_ms=2000 WHERE id=1",[])?;db.execute("UPDATE entry SET size=size+1,modified=modified+10 WHERE id%20=0",[])?;}
        let r=bench(&mut a,&mut b,"compare",2,rounds)?;eprintln!("compare: {r}");evidence.insert("compare".into(),r);
    }
    oversize(&mut a,false,n)?;oversize(&mut b,true,n)?;
    let out=json!({"record_rows":n,"sqlite":rusqlite::version(),"normal_operation_parity":"save,status,replace,compare,forget","negative_scenarios_per_branch":7,"actual_overlimit_refusals_per_branch":2,"coherent_same_id_substitution":{"before":"accepted","after":"rolled_back"},"workloads":evidence});
    fs::write(folder.join("result.json"),serde_json::to_string_pretty(&out)?)?;println!("{out}");
    Ok(())
}
