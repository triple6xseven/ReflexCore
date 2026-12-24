// Fixture owns its in-memory database. Only the candidate row decoder is narrowed
// to the identity relevant to the rank; no filesystem verification is simulated.
#[derive(Clone, Copy)] struct Record(i64, &'static str, bool, Option<i64>, Option<i64>);
fn expected(rows:&[Record])->Output {
    let mut dated=Vec::new();
    for (i,&Record(scope,ext,dir,time,size)) in rows.iter().enumerate(){
        if scope!=1 || ext!="LOG" || dir {continue;}
        match time {None=>return(None,"undated",None), Some(t) if (10..20).contains(&t)=>dated.push((i as i64+1,size)), _=>{}}
    }
    let n=Some(dated.len() as u64);
    if dated.is_empty(){return(n,"none",None)}
    if dated.iter().any(|(_,v)|v.is_none_or(|v|v<0)){return(n,"unconfirmed",None)}
    let maximum=dated.iter().map(|(_,size)|*size).max().unwrap();
    let mut best=dated.iter().filter(|(_,size)|*size==maximum);
    let id=best.next().unwrap().0;
    if best.next().is_some(){(n,"tie",None)}else{(n,"candidate",Some(id))}
}
fn main()->Result<()>{
    let mut db=Connection::open_in_memory()?; db.execute_batch(SCHEMA)?;
    for s in 1..=2{
        db.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES (?1,?1,1,1,1,0,'complete',11,0,100)",[s])?;
        db.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES (?1,?1,'','ROOT')",[s])?;
    }
    let log=|t,z|Record(1,"LOG",false,t,z);
    assert_eq!(milliseconds(0),None);
    let rows=[log(milliseconds(0),Some(20)),log(Some(10),Some(10)),log(Some(19),Some(20)),
        log(Some(20),Some(100)),log(Some(9),Some(100)),log(Some(10),None),log(Some(10),Some(-1)),
        log(None,None),log(Some(11),Some(0)),Record(2,"LOG",false,None,Some(20)),
        Record(1,"TXT",false,None,Some(20)),Record(1,"LOG",true,None,Some(20))];
    let mut before_fail=0; let mut after_pass=0;let mut unaffected=0;
    for length in 0..=3{
        for mut k in 0..rows.len().pow(length){
            let mut selected=Vec::new(); let tx=db.transaction()?;
            for i in 0..length{
                let r=rows[k%rows.len()];k/=rows.len();
                tx.execute("INSERT INTO entry(id,scope,parent,name,name_key,extension,is_directory,size,modified,attributes) VALUES(?1,?2,?2,'x','X',?3,?4,?5,?6,0)",params![i+1,r.0,r.1,r.2,r.4,r.3])?;selected.push(r);
            }
            let want=expected(&selected);
            let old=before::read(&tx)?;let new=after::read(&tx)?;
            if old!=want{before_fail+=1;}else{unaffected+=1;assert_eq!(old,new);}
            assert_eq!(new,want);after_pass+=1;
            tx.rollback()?;
        }
    }
    for candidate in [false,true] {
        let cancelled=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag=cancelled.clone();
        db.progress_handler(1,Some(move ||flag.load(std::sync::atomic::Ordering::Relaxed)))?;
        let tx=db.transaction()?;
        cancelled.store(true,std::sync::atomic::Ordering::Relaxed);
        let error=if candidate{after::read(&tx)}else{before::read(&tx)}.unwrap_err();
        assert_eq!(error.downcast_ref::<rusqlite::Error>().and_then(|e|e.sqlite_error_code()),Some(rusqlite::ErrorCode::OperationInterrupted));
        cancelled.store(false,std::sync::atomic::Ordering::Relaxed);
        tx.rollback()?;
        db.progress_handler(0,None::<fn()->bool>)?;
    }
    let tx=db.transaction()?;
    assert_eq!(after::read(&tx)?,(Some(0),"none",None)); tx.rollback()?;
    println!("sqlite={} combinations={after_pass} before_pass={unaffected} before_fail={before_fail} after_pass={after_pass}",rusqlite::version());
    Ok(())
}
