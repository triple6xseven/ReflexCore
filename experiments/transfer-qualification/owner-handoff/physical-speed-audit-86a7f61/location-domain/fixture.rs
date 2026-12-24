#![allow(dead_code)]
mod before; mod after;
use std::{alloc::{GlobalAlloc, Layout,System}, fs, path::Path,
    sync::{Arc,atomic::{AtomicBool,AtomicU64,Ordering}}, time::{Instant,Duration}};
use rusqlite::{Connection,params,ffi};
use serde_json::{Value,json};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
struct Counting;
static ALLOCS: AtomicU64=AtomicU64::new(0);
static BYTES: AtomicU64=AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self,l:Layout)->*mut u8 { ALLOCS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(l.size() as u64,Ordering::Relaxed); System.alloc(l) }
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8 { ALLOCS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(l.size() as u64,Ordering::Relaxed); System.alloc_zeroed(l) }
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8 { ALLOCS.fetch_add(1,Ordering::Relaxed); BYTES.fetch_add(n as u64,Ordering::Relaxed); System.realloc(p,l,n) }
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){System.dealloc(p,l)}
}
#[global_allocator] static ALLOC:Counting=Counting;
fn fill(db:&mut Connection,n:i64,dirs:i64) -> Result<()>{
    db.execute_batch(before::schema())?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-300000; PRAGMA foreign_keys=ON")?;
    let tx=db.transaction()?;
    // One large generated scope and an independent external scope. No real file data.
    tx.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'C:\\Fixture',3,?1,?2,0,'complete',0,0,0),(2,'C:\\Other',3,1,1,0,'complete',0,0,0)",params![n,dirs])?;
    tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES (1,1,'','C:\\FIXTURE'),(5001,2,'OTHER','C:\\FIXTURE\\FOLDER01337')",[])?;
    tx.execute("WITH RECURSIVE d(i) AS(SELECT 2 UNION ALL SELECT i+1 FROM d WHERE i<?1)
        INSERT INTO directory(id,scope,relative,path_key) SELECT i,1,printf('Folder%05d',i),printf('C:\\FIXTURE\\FOLDER%05d',i) FROM d", [dirs])?;
    tx.execute("UPDATE directory SET relative='Архив',path_key='C:\\FIXTURE\\АРХИВ' WHERE id=2",[])?;
    tx.execute("WITH RECURSIVE seq(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<?1)
      INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,created,modified,attributes,file_id)
      SELECT i,1,1+i%?2,printf('file%07d',i/2),printf('FILE%07d',i/2),CASE i%3 WHEN 0 THEN 'TXT' WHEN 1 THEN 'LOG' ELSE 'MD' END,
      i%17=0,CASE WHEN i%11=0 THEN NULL ELSE i%50000 END,CASE WHEN i%13=0 THEN NULL ELSE i%300-150 END,CASE WHEN i%9=0 THEN NULL ELSE i%123 END,0,'0123456789abcdef0123456789abcdef' FROM seq",params![n,dirs])?;
    tx.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes) VALUES(2,5001,'external','EXTERNAL','TXT',0,22,0)",[])?;
    // A cross-scope parent is representable by the schema's separate FKs.
    // It must remain excluded from a location-filtered count and page.
    tx.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes) VALUES(1,5001,'wrong-scope','WRONG-SCOPE','TXT',0,22,0)",[])?;
    tx.execute_batch("CREATE INDEX entry_parent_extension ON entry(scope,parent,extension);
    CREATE INDEX entry_directory_parent ON entry(parent);")?;
    tx.commit()?;
    Ok(())
}
fn wire(body:&Value)->Value{
    let mut body=body.clone();body["scope"]=1.into();body["generation"]=3.into();json!({"query_id":991,"query":body})
}
fn scrub(mut reply:Value)->Value{
    for key in ["elapsed_ms","page_elapsed_ms","count_elapsed_ms"]{reply.as_object_mut().unwrap().remove(key);}
    reply
}
fn query(db:&mut Connection,candidate:bool,body:&Value,pubfn:&mut dyn FnMut(Value)->Result<()>) -> Result<Value>{
    let c=Arc::new(AtomicBool::new(false));let end=Instant::now()+Duration::from_secs(30);
    if candidate {after::invoke(db,wire(body),&c,end,pubfn)}else{before::invoke(db,wire(body),&c,end,pubfn)}
}
fn compare(db:&mut Connection,body:&Value, legacy:bool) -> Result<()>{
    let mut pa=None;let mut pb=None;
    let a=query(db,false,body,&mut |v|{pa=Some(scrub(v));Ok(())})?;
    let b=query(db,true,body,&mut |v|{pb=Some(scrub(v));Ok(())})?;
    assert_eq!(pa,pb,"first page: {body}");
    assert_eq!(scrub(a),scrub(b),"terminal: {body}");
    if legacy{
        let body=wire(body)["query"].clone();
        assert_eq!(scrub(before::legacy(db,body.clone())?),scrub(after::legacy(db,body.clone())?),"legacy: {body}");
    }
    Ok(())
}
fn cancellation(db:&mut Connection,body:&Value)->Result<()>{
    for candidate in [false,true]{
        let f=if candidate{after::invoke}else{before::invoke};
        for scenario in 0..3 {
            let stop=Arc::new(AtomicBool::new(scenario==0));
            let end=if scenario==1{Instant::now()}else{Instant::now()+Duration::from_secs(30)};
            let mut first=0;
            let response=f(db,wire(body),&stop,end,&mut |_v|{first+=1;stop.store(true,Ordering::Release);Ok(())});
            assert!(response.is_err());assert!(db.is_autocommit());assert_eq!(first,if scenario==2{1}else{0});
        }
    }
    Ok(())
}
fn stable_snapshot(db:&mut Connection,path:&Path)->Result<()>{
    let writer=Connection::open(path)?;
    for candidate in [false,true] {
        let body=json!({"path":"FOLDER01337","limit":50});
        let previous=query(db,candidate,&body,&mut |_|Ok(()))?["total"].as_i64().unwrap();
        let reply=query(db,candidate,&body,&mut |_|{
            writer.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes)
                VALUES (1,1337,'late','LATE','TXT',0,0,0)",[])?;
            Ok(())
        })?;
        assert_eq!(reply["total"],previous);
        let fresh=query(db,candidate,&body,&mut |_|Ok(()))?;
        assert_eq!(fresh["total"],previous+1);
        writer.execute("DELETE FROM entry WHERE scope=1 AND parent=1337 AND name='late'",[])?;
    }
    Ok(())
}
fn cache(db:&Connection,op:i32)->i32{
    let mut current=0;let mut high=0;
    let rc=unsafe{ffi::sqlite3_db_status(db.handle(),op,&mut current,&mut high,1)};
    assert_eq!(rc,ffi::SQLITE_OK);current
}
#[derive(Clone,Copy)] struct Sample {
    first_ms:f64,total_ms:f64,allocs:u64,bytes:u64,sqlite_peak_delta:i64,cache_hit:i32,cache_miss:i32,
}
fn sample(db:&mut Connection,candidate:bool,body:&Value)->Result<Sample>{
    cache(db,ffi::SQLITE_DBSTATUS_CACHE_HIT);
    cache(db,ffi::SQLITE_DBSTATUS_CACHE_MISS);
    let used=unsafe{ffi::sqlite3_memory_used()};
    unsafe{ffi::sqlite3_memory_highwater(1)};
    let a=ALLOCS.load(Ordering::Relaxed);let b=BYTES.load(Ordering::Relaxed);let start=Instant::now();let mut first_ms=0.;
    let result=query(db,candidate,body,&mut |v|{std::hint::black_box(v);first_ms=start.elapsed().as_secs_f64()*1000.;Ok(())})?;
    std::hint::black_box(result);
    let total_ms=start.elapsed().as_secs_f64()*1000.;
    Ok(Sample{first_ms,total_ms,allocs:ALLOCS.load(Ordering::Relaxed)-a,bytes:BYTES.load(Ordering::Relaxed)-b,
        sqlite_peak_delta:unsafe{ffi::sqlite3_memory_highwater(0)}-used,cache_hit:cache(db,ffi::SQLITE_DBSTATUS_CACHE_HIT),cache_miss:cache(db,ffi::SQLITE_DBSTATUS_CACHE_MISS)})
}
fn report(samples:&[Sample])->Value{
    let st=|f:fn(&Sample)->f64|{let mut v:Vec<_>=samples.iter().map(f).collect();v.sort_by(f64::total_cmp);
        json!({"p50":v[(v.len()-1)/2],"p95":v[((v.len()*95).div_ceil(100)-1).min(v.len()-1)]})};
    json!({"first_ms":st(|s|s.first_ms),"total_ms":st(|s|s.total_ms),"rust_allocations":st(|s|s.allocs as f64),"rust_allocated_bytes":st(|s|s.bytes as f64),
        "sqlite_peak_delta_bytes":st(|s|s.sqlite_peak_delta as f64),"cache_hits":st(|s|s.cache_hit as f64),"cache_misses":st(|s|s.cache_miss as f64)})
}
fn ops(db:&mut Connection,candidate:bool,body:&Value)->Result<Value>{
    let hits=Arc::new(AtomicU64::new(0));let count=Arc::clone(&hits);
    let hook=move ||{count.fetch_add(1,Ordering::Relaxed);false};
    let mut first=0;
    let mut publisher=|_|{first=hits.load(Ordering::Relaxed);Ok(())};
    let r=if candidate{after::invoke_counted(db,wire(body),hook,&mut publisher)}else{before::invoke_counted(db,wire(body),hook,&mut publisher)}?;
    Ok(json!({"first_1k_vm_hooks":first,"total_1k_vm_hooks":hits.load(Ordering::Relaxed),"rows":r["rows"].as_array().unwrap().len(),"total":r["total"]}))
}
fn bench(db:&mut Connection,body:&Value,rounds:usize)->Result<Value>{
    compare(db,body,false)?;
    sample(db,false,body)?;sample(db,true,body)?;
    let mut a=Vec::new();let mut b=Vec::new();
    for i in 0..rounds {
        if i%2==0{a.push(sample(db,false,body)?);b.push(sample(db,true,body)?)}else{b.push(sample(db,true,body)?);a.push(sample(db,false,body)?)}
    }
    Ok(json!({"rounds":rounds,"before":report(&a),"after":report(&b),"vm_before":ops(db,false,body)?,"vm_after":ops(db,true,body)?}))
}
fn main()->Result<()>{
    let mut args=std::env::args().skip(1);let dir=args.next().unwrap();let n=args.next().map(|x|x.parse().unwrap()).unwrap_or(995999);let rounds=args.next().map(|x|x.parse().unwrap()).unwrap_or(15);
    let folder=Path::new(&dir);fs::create_dir_all(folder)?;
    let small_path=folder.join("small.sqlite");assert!(!small_path.exists());
    let mut small=Connection::open(&small_path)?;fill(&mut small,30_000,4001)?;
    // Exactly cap-1 and cap row counts in distinct directories.
    small.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(4002,1,'EDGE8192','ROOT\\EDGE8192'),(4003,1,'EDGE8193','ROOT\\EDGE8193')",[])?;
    for (id,len) in [(4002,8192),(4003,8193)]{
        small.execute("WITH RECURSIVE n(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?1)
           INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,size,attributes)
           SELECT 1,?2,printf('edge%d',i),printf('EDGE%d',i),'TXT',0,1,0 FROM n",params![len,id])?;
    }
    let mut parity=0;
    for indexed in [true,false]{
        if !indexed{small.execute("DROP INDEX entry_parent_extension",[])?;}
        for sort in ["name","size","modified","created","path"]{for desc in [false,true]{for offset in [0,5,50_000]{
            for filter in [json!({"path":"FOLDER01337","name":""}),json!({"path":"C:/Fixture/архив"}),json!({"path":"MISSING"}),json!({"path":"EDGE8192"}),json!({"path":"EDGE8193"}),
                json!({"path":"FOLDER","extension":"TXT","min_bytes":2}),json!({"path":"FOLDER01337","name":"file","kind":"file"}),json!({"path":""})] {
                let mut body=filter;body["sort"]=sort.into();body["descending"]=desc.into();body["offset"]=offset.into();body["limit"]=11.into();
                compare(&mut small,&body,true)?;parity+=1;
            }
        }}}
        cancellation(&mut small,&json!({"path":"FOLDER01337","limit":1}))?;
    }
    small.execute("CREATE INDEX entry_parent_extension ON entry(scope,parent,extension)",[])?;
    stable_snapshot(&mut small,&small_path)?;
    // Skip the adaptive location plan for high directory counts.
    small.execute("UPDATE scope SET dirs=4097 WHERE id=1",[])?;
    compare(&mut small,&json!({"path":"FOLDER01337","limit":50}),true)?;parity+=1;
    drop(small);
    eprintln!("qualification: {parity} preview and one-shot parity; 12 cancel deadlines, 2 WAL snapshots");
    if n==0{return Ok(())}
    let path=folder.join("large.sqlite");assert!(!path.exists());
    let mut db=Connection::open(&path)?;fill(&mut db,n,4001)?;
    let mut workloads=serde_json::Map::new();
    for (name,body) in [
        ("sparse_name",json!({"path":"FOLDER01337","sort":"name","limit":50})),
        ("sparse_path_sort",json!({"path":"FOLDER01337","sort":"path","limit":50})),
        ("sparse_size",json!({"path":"FOLDER01337","sort":"size","descending":true,"limit":50})),
        ("absent",json!({"path":"NOT-THERE","limit":50})),
        ("broad_prefix",json!({"path":"FOLDER000","limit":50})),
        ("whole_root",json!({"path":"C:/Fixture","limit":50})),
        ("exact_name_control",json!({"name":"file0000650","exact":true,"limit":50})),
        ("combined_control",json!({"path":"FOLDER01337","extension":"TXT","limit":50})),
    ]{
        let r=bench(&mut db,&body,rounds)?;eprintln!("{name}: {r}");
        workloads.insert(name.into(),r);
    }
    let report=json!({"rows":n,"dirs":4001,"sqlite":rusqlite::version(),"parity_cases":parity,"cancellation_deadline_cases":12,"wal_read_snapshots":2,"workloads":workloads});
    fs::write(folder.join("result.json"),serde_json::to_string_pretty(&report)?)?;
    println!("{report}"); Ok(())
}
