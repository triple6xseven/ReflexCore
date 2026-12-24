mod before;mod after;
use rusqlite::{Connection,params,ffi};
use std::path::Path;
use std::sync::{Arc,atomic::{AtomicUsize,Ordering}};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
const STUDY:&str="owned-eval-fixture";
const PROFILE:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA:&str="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const BAD:&str="cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
fn initialize(path:&Path)->Result<Connection>{
    let db=Connection::open(path)?;
    before::setup(&db)?;
    let tx=db.unchecked_transaction()?;
    for id in 1..=256i64{
        let study=if id%5==0{"other-fixture"}else{STUDY};
        let profile=if id%7==0{BAD}else{PROFILE};
        let generations=if id%11==0{2}else{1};
        tx.execute("INSERT INTO attempt(id,campaign,profile,recipe,status,seconds,generations,updates,microbatches) VALUES(?1,?2,?3,'fixture','ended',0,?4,0,0)",params![id,study,profile,generations])?;
        if id%3!=0{tx.execute("INSERT INTO evaluation_receipt VALUES(?1,?2)",params![id,if id%13==0{BAD}else{SHA}])?;}
    }
    tx.execute("INSERT INTO attempt(id,campaign,profile,recipe,status,seconds,generations,updates,microbatches) VALUES(257,?1,?2,'fixture','unknown',0,1,0,0)",params![STUDY,PROFILE])?;
    tx.execute("INSERT INTO evaluation_receipt VALUES(257,?1)",[SHA])?;tx.commit()?;
    Ok(db)
}
fn wanted(i:u64)->bool{i<=256&&i>0&&i%3!=0&&i%5!=0&&i%7!=0&&i%11!=0&&i%13!=0}
fn controls(path:&Path,db:&Connection)->Result<usize>{
    let a=before::open(path)?;let b=after::open(path)?;let mut n=0;
    for id in 0..=258u64{
        for (s,p,h,expected) in [(STUDY,PROFILE,SHA,wanted(id)),("foreign",PROFILE,SHA,false),(STUDY,"foreign",SHA,false),(STUDY,PROFILE,"foreign",false)]{
            assert_eq!(a.confirmed(s,id,p,h)?,expected);assert_eq!(b.confirmed(s,id,p,h)?,expected);n+=1;
        }
    }
    for id in [i64::MAX as u64+1,u64::MAX]{
        assert_eq!(a.confirmed(STUDY,id,PROFILE,SHA).unwrap_err().to_string(),b.confirmed(STUDY,id,PROFILE,SHA).unwrap_err().to_string());n+=1;
    }
    // Same WAL snapshot may not infer terminal evidence after writer completion.
    assert!(!a.confirmed(STUDY,257,PROFILE,SHA)?);assert!(!b.confirmed(STUDY,257,PROFILE,SHA)?);
    db.execute("UPDATE attempt SET status='ended' WHERE id=257",[])?;
    assert!(!a.confirmed(STUDY,257,PROFILE,SHA)?);assert!(!b.confirmed(STUDY,257,PROFILE,SHA)?);
    let ar=before::open(path)?;let br=after::open(path)?;assert!(ar.confirmed(STUDY,257,PROFILE,SHA)?);assert!(br.confirmed(STUDY,257,PROFILE,SHA)?);n+=3;
    drop((a,b,ar,br));
    let missing=path.with_file_name("missing.sqlite");
    assert!(!before::open(&missing)?.confirmed(STUDY,u64::MAX,PROFILE,SHA)?);assert!(!after::open(&missing)?.confirmed(STUDY,u64::MAX,PROFILE,SHA)?);assert!(!missing.exists());n+=1;
    let empty=path.with_file_name("empty.sqlite");drop(Connection::open(&empty)?);
    assert!(!before::open(&empty)?.confirmed(STUDY,1,PROFILE,SHA)?);assert!(!after::open(&empty)?.confirmed(STUDY,1,PROFILE,SHA)?);n+=1;
    let malformed=path.with_file_name("malformed.sqlite");let db=Connection::open(&malformed)?;db.execute("CREATE TABLE evaluation_receipt(attempt INTEGER PRIMARY KEY)",[])?;
    let a=before::open(&malformed)?;let b=after::open(&malformed)?;
    for id in [1,u64::MAX]{assert_eq!(a.confirmed(STUDY,id,PROFILE,SHA).unwrap_err().to_string(),b.confirmed(STUDY,id,PROFILE,SHA).unwrap_err().to_string());n+=1;}
    Ok(n)
}
#[repr(C)]struct Timespec{sec:i64,nsec:i64}
unsafe extern "C"{fn clock_gettime(clock:i32,t:*mut Timespec)->i32;}
fn cpu()->f64{let mut t=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut t)},0);t.sec as f64*1000.+t.nsec as f64/1e6}
fn counts(path:&Path,n:usize)->Result<[usize;2]>{
    let mut a=before::open(path)?;let mut b=after::open(path)?;
    let ca=Arc::new(AtomicUsize::new(0));let cb=Arc::new(AtomicUsize::new(0));
    before::authorizer(&mut a,ca.clone());after::authorizer(&mut b,cb.clone());
    for id in 1..=n as u64{assert_eq!(a.confirmed(STUDY,id,PROFILE,SHA)?,wanted(id));assert_eq!(b.confirmed(STUDY,id,PROFILE,SHA)?,wanted(id));}
    Ok([ca.load(Ordering::Relaxed),cb.load(Ordering::Relaxed)])
}
fn trial(path:&Path,fast:bool,n:usize)->Result<[f64;4]>{
    let a=if fast{None}else{Some(before::open(path)?)};let b=if fast{Some(after::open(path)?)}else{None};
    let prior=unsafe{ffi::sqlite3_memory_used()};unsafe{ffi::sqlite3_memory_highwater(1);}
    let t=cpu();let wall=std::time::Instant::now();
    for j in 0..n{let id=(j%256+1) as u64;let got=if fast{b.as_ref().unwrap().confirmed(STUDY,id,PROFILE,SHA)?}else{a.as_ref().unwrap().confirmed(STUDY,id,PROFILE,SHA)?};assert_eq!(got,wanted(id));}
    let elapsed=cpu()-t;let w=wall.elapsed().as_secs_f64()*1000.;let peak=unsafe{ffi::sqlite3_memory_highwater(0)}-prior;let retained=unsafe{ffi::sqlite3_memory_used()}-prior;
    Ok([elapsed,w,peak as f64,retained as f64])
}
fn main()->Result<()>{
    let dir=std::env::args().nth(1).expect("owned new dir");let p=Path::new(&dir);std::fs::create_dir(p)?;let path=p.join("ledger.sqlite");
    let writer=initialize(&path)?;let control=controls(&path,&writer)?;let prepare_controls=counts(&path,256)?;
    let mut result=serde_json::Map::new();
    for n in [1,8,64,256]{
        trial(&path,false,n)?;trial(&path,true,n)?;
        let(mut a,mut b)=(Vec::new(),Vec::new());
        for i in 0..21{if i%2==0{a.push(trial(&path,false,n)?);b.push(trial(&path,true,n)?);}else{b.push(trial(&path,true,n)?);a.push(trial(&path,false,n)?);}}
        let median=|v:&Vec<[f64;4]>,k:usize|{let mut z=v.iter().map(|x|x[k]).collect::<Vec<_>>();z.sort_by(f64::total_cmp);z[z.len()/2]};
        result.insert(n.to_string(),serde_json::json!({"before":a,"after":b,"before_medians":[median(&a,0),median(&a,1),median(&a,2),median(&a,3)],"after_medians":[median(&b,0),median(&b,1),median(&b,2),median(&b,3)]}));
    }
    println!("{}",serde_json::to_string_pretty(&serde_json::json!({"controls":control,"sqlite":rusqlite::version(),"authorizer_callbacks_256":prepare_controls,"legend":["CPU ms","wall ms","sqlite peak delta bytes","sqlite retained delta bytes"],"workloads":result}))?);
    Ok(())
}
