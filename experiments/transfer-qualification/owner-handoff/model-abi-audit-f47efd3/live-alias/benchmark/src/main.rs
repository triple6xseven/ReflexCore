use rusqlite::{Connection,Result,TransactionBehavior,params,params_from_iter,types::Value,StatementStatus};
use std::{collections::BTreeSet,time::Instant,fs,path::PathBuf};
const SCHEMA:&str=include_str!("schema.sql");
const PRIOR:&str=include_str!("tree-prior.sql");
const SINGLE:&str=include_str!("tree-single.sql");
const MULTI:&str=include_str!("tree-multi.sql");
const LEGACY:&str=include_str!("tree-legacy.sql");
const LEGACY_MULTI:&str=include_str!("tree-legacy-multi.sql");
const REFRESH_PRIOR:&str=include_str!("refresh-prior.sql");
const REFRESH_TEMPLATE:&str=include_str!("refresh-template.sql");
const N:usize=999_990; // nine directory rows + <= N files stays below 1m root scope entries
const REPEATS:usize=3;
#[derive(Debug,Clone)] struct Sample{ms:f64,tx:f64,vm:i64,rows:Vec<String>}
struct Scratch(PathBuf);impl Drop for Scratch{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
fn plan(db:&Connection,sql:&str,values:&[Value])->Result<Vec<String>>{let mut stmt=db.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;stmt.query_map(params_from_iter(values),|r|r.get(3))?.collect()}
fn vals(scope:i64,path:&str)->Vec<Value>{vec![Value::Integer(scope),Value::Integer(scope),Value::Text(path.into()),Value::Text(format!("{path}\\")),Value::Text(format!("{path}]")),Value::Integer(2049)]}
fn tree(db:&mut Connection,sql:&str,values:&[Value])->Result<Sample>{
    let tx_start=Instant::now();let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let start=Instant::now();let (rows,vm)={let mut st=tx.prepare(sql)?;let mut rows=st.query_map(params_from_iter(values),|r|r.get::<_,String>(0))?.collect::<Result<Vec<_>>>()?;rows.sort();(rows,i64::from(st.get_status(StatementStatus::VmStep)))};
    let ms=start.elapsed().as_secs_f64()*1000.;tx.commit()?;Ok(Sample{ms,tx:tx_start.elapsed().as_secs_f64()*1000.,vm,rows})
}
fn median(mut v:Vec<f64>)->f64{v.sort_by(f64::total_cmp);v[v.len()/2]}
fn report(label:&str, prior:&[Sample],next:&[Sample]){
    // All repetitions re-read the same committed metadata. The 2049-row
    // overflow sentinel is still exact in this fixture (alias IDs sorted).
    for (a,b) in prior.iter().zip(next){assert_eq!(a.rows,b.rows,"{label} result mismatch");}
    let (a,b)=(median(prior.iter().map(|s|s.ms).collect()),median(next.iter().map(|s|s.ms).collect()));
    let (at,bt)=(median(prior.iter().map(|s|s.tx).collect()),median(next.iter().map(|s|s.tx).collect()));
    println!("{label}: rows={} ms={a:.3}->{b:.3} tx_ms={at:.3}->{bt:.3} vm={}->{} ratio={:.3} all_ms={:?}/{:?}",prior[0].rows.len(),prior[0].vm,next[0].vm,a/b,prior.iter().map(|s|s.ms).collect::<Vec<_>>(),next.iter().map(|s|s.ms).collect::<Vec<_>>());
}
fn compare_tree(db:&mut Connection,label:&str,scope:i64,path:&str,optimized:&str)->Result<()> {
    let values=vals(scope,path);println!("{label} prior_plan={:?} optimized_plan={:?}",plan(db,PRIOR,&values)?,plan(db,optimized,&values)?);
    let mut a=vec![];let mut b=vec![];
    let repeats=if std::env::var_os("MINIMUM_PANEL").is_some(){1}else{REPEATS};
    for run in 0..repeats{if run%2==0{a.push(tree(db,PRIOR,&values)?);b.push(tree(db,optimized,&values)?);}else{b.push(tree(db,optimized,&values)?);a.push(tree(db,PRIOR,&values)?);}}
    report(label,&a,&b);Ok(())
}
fn key(row:&rusqlite::Row<'_>)->Result<String>{
    // Independent equality includes the complete cached observation needed by
    // the actual readback path, not just row count: ID, relative, name, size,
    // timestamps, and attributes.
    Ok(format!("{}|{}|{}|{:?}|{:?}|{:?}|{}",row.get::<_,i64>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,Option<i64>>(3)?,row.get::<_,Option<i64>>(4)?,row.get::<_,Option<i64>>(5)?,row.get::<_,i64>(6)?))
}
fn refresh(db:&mut Connection,ids:&[String],optimized:Option<&str>)->Result<Sample>{
    let tx_start=Instant::now();let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;let start=Instant::now();let mut rows=Vec::new();let mut vm=0;
    if let Some(source)=optimized{
        let marks=vec!["?";ids.len()].join(",");let sql=REFRESH_TEMPLATE.replace("{source}",source).replace("{marks}",&marks);
        let mut values=vec![Value::Integer(1)];values.extend(ids.iter().cloned().map(Value::Text));values.push(Value::Integer(2049));
        let mut st=tx.prepare(&sql)?;rows=st.query_map(params_from_iter(values),|r|Ok(format!("{}|{}",r.get::<_,String>(7)?,key(r)?)))?.collect::<Result<Vec<_>>>()?;vm=i64::from(st.get_status(StatementStatus::VmStep));
    }else{
        let mut st=tx.prepare(REFRESH_PRIOR)?;for id in ids{let left=2049-rows.len() as i64;let mut next=st.query_map(params![1,id,left],|r|Ok(format!("{id}|{}",key(r)?)))?.collect::<Result<Vec<_>>>()?;rows.append(&mut next);if rows.len()>=2049{break;}}vm=i64::from(st.get_status(StatementStatus::VmStep));
    }
    rows.sort();let ms=start.elapsed().as_secs_f64()*1000.;tx.commit()?;Ok(Sample{ms,tx:tx_start.elapsed().as_secs_f64()*1000.,vm,rows})
}
fn compare_refresh(db:&mut Connection,label:&str,n:usize,source:&str,repeats:usize)->Result<()> {
    let ids=(0..n).map(|i|format!("pair{i:04}")).collect::<Vec<_>>();let mut a=vec![];let mut b=vec![];
    let marks=vec!["?";n].join(",");let sql=REFRESH_TEMPLATE.replace("{source}",source).replace("{marks}",&marks);let mut values=vec![Value::Integer(1)];values.extend(ids.iter().cloned().map(Value::Text));values.push(Value::Integer(2049));
    println!("{label} prior_plan={:?} batch_plan={:?}",plan(db,REFRESH_PRIOR,&[Value::Integer(1),Value::Text(ids[0].clone()),Value::Integer(2049)])?,plan(db,&sql,&values)?);
    for run in 0..repeats{if run%2==0{a.push(refresh(db,&ids,None)?);b.push(refresh(db,&ids,Some(source))?)}else{b.push(refresh(db,&ids,Some(source))?);a.push(refresh(db,&ids,None)?);}}
    report(label,&a,&b);Ok(())
}
fn populate(db:&mut Connection)->Result<()> {
    db.execute_batch(SCHEMA)?;db.pragma_update(None,"foreign_keys",true)?;db.pragma_update(None,"journal_mode","WAL")?;db.pragma_update(None,"synchronous","NORMAL")?;db.pragma_update(None,"cache_size",-8192)?;db.pragma_update(None,"temp_store",1)?;
    let tx=db.transaction()?;tx.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(1,'root',1,0,0,0,'complete',1,0,0)",[])?;
    for (i,p) in ["tiny","quiet","wide","empty","tiny\\nested","tiny-other","many","cap",""].into_iter().enumerate(){tx.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(?,1,?,?)",params![i as i64+1,p,p])?;}
    for (i,(dir,id)) in [(1,"tiny-alias"),(2,"tiny-alias"),(5,"nested-alias"),(2,"nested-alias"),(6,"adjacent"),(2,"adjacent"),(1,"lonely")].into_iter().enumerate(){tx.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size,created,modified) VALUES(1,?,?,?,'BIN',0,0,?,?,1,2)",params![dir,format!("s{i}"),format!("S{i}"),id,i as i64+2])?;}
    // 32 bounded identity-pairs (64 rows) and 2049 limit-control pairs.
    tx.execute_batch("WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<31) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size,created,modified) SELECT 1,7,printf('paira%d',i),printf('PAIRA%d',i),'BIN',0,0,printf('pair%04d',i),i+1,1,2 FROM n; WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<31) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size,created,modified) SELECT 1,2,printf('pairb%d',i),printf('PAIRB%d',i),'BIN',0,0,printf('pair%04d',i),i+3,1,2 FROM n; WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<2048) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size) SELECT 1,8,printf('capa%d',i),printf('CAPA%d',i),'BIN',0,0,printf('cap%04d',i),i+1 FROM n; WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<2048) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size) SELECT 1,2,printf('capb%d',i),printf('CAPB%d',i),'BIN',0,0,printf('cap%04d',i),i+2 FROM n;")?;
    let already:i64=tx.query_row("SELECT count(*) FROM entry",[],|r|r.get(0))?;let filler=N as i64-already;
    tx.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<?) INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size,created,modified) SELECT 1,CASE WHEN i<=250000 THEN 3 ELSE 2 END,printf('f%08d',i),printf('F%08d',i),'BIN',0,0,printf('id%016d',i),i%103,1,2 FROM n",[filler])?;
    tx.execute_batch("CREATE INDEX entry_parent_extension ON entry(scope,parent,extension); CREATE INDEX entry_directory_parent ON entry(parent);")?;tx.commit()?;
    let count:i64=db.query_row("SELECT count(*) FROM entry",[],|r|r.get(0))?;assert_eq!(count,N as i64);println!("single-scope metadata rows={count}");Ok(())
}
fn main()->Result<()> {
    let root=std::env::temp_dir().join(format!("rc-alias-plan-owned-{}",std::process::id()));fs::create_dir(&root).expect("owned fresh dir");let _scratch=Scratch(root.clone());let path=root.join("metadata.sqlite3");
    let mut db=Connection::open(path)?;println!("SQLite bundled version {}",rusqlite::version());populate(&mut db)?;
    let minimum=std::env::var_os("MINIMUM_PANEL").is_some();
    if minimum {
        // Disk-full left tiny/empty results complete. Obtain first the agreed
        // remaining batch and wide controls; one matched pair is explicitly
        // diagnostic (not a median of three). The SQL and dataset are unchanged.
        compare_refresh(&mut db,"single-refresh-8 diagnostic",8,"entry e NOT INDEXED",1)?;
        compare_refresh(&mut db,"single-refresh-32 diagnostic",32,"entry e NOT INDEXED",1)?;
        compare_tree(&mut db,"single/wide diagnostic",1,"wide",SINGLE)?;
        compare_tree(&mut db,"single/cap diagnostic",1,"cap",SINGLE)?;
    } else {
        for path in ["tiny","empty","wide","quiet","cap"]{compare_tree(&mut db,&format!("single/{path}"),1,path,SINGLE)?;}
        // Actual caller skips empty tree from known totals; the raw SQL comparison above is conservative.
        compare_refresh(&mut db,"single-refresh-8",8,"entry e NOT INDEXED",3)?;
        compare_refresh(&mut db,"single-refresh-32",32,"entry e NOT INDEXED",2)?;
    }
    db.execute("INSERT INTO scope(id,root,generation,files,dirs,skipped,coverage,scanned_ms,elapsed_ms,logical) VALUES(2,'other',1,0,0,0,'complete',1,0,0)",[])?;db.execute("INSERT INTO directory(id,scope,relative,path_key) VALUES(10,2,'tiny','tiny')",[])?;db.execute("INSERT INTO entry(scope,parent,name,name_key,extension,is_directory,attributes,file_id,size) VALUES(2,10,'l','L','BIN',0,0,'lonely',1)",[])?;
    compare_tree(&mut db,"multi/large-tiny",1,"tiny",MULTI)?;compare_tree(&mut db,"multi/small-tiny",2,"tiny",MULTI)?;compare_refresh(&mut db,"multi-refresh-8",8,"entry e",if minimum{1}else{2})?;
    db.execute_batch("DROP INDEX entry_parent_extension; DROP INDEX entry_directory_parent;")?;compare_tree(&mut db,"legacy/multi-tiny",1,"tiny",LEGACY_MULTI)?;
    db.execute("DELETE FROM scope WHERE id=2",[])?;compare_tree(&mut db,"legacy/single-tiny",1,"tiny",LEGACY)?;
    // Separate optional migration suggestion, never part of production patch.
    db.execute_batch("CREATE INDEX entry_parent_extension ON entry(scope,parent,extension); CREATE INDEX entry_directory_parent ON entry(parent);")?;
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;let pages_before:i64=db.pragma_query_value(None,"page_count",|r|r.get(0))?;let size:i64=db.pragma_query_value(None,"page_size",|r|r.get(0))?;let start=Instant::now();db.execute_batch("CREATE INDEX alias_scope_id_diagnostic ON entry(scope,file_id)")?;let build_ms=start.elapsed().as_secs_f64()*1000.;let pages_after:i64=db.pragma_query_value(None,"page_count",|r|r.get(0))?;
    println!("OPTIONAL index migration build_ms={build_ms:.3}, page_bytes_delta={}",(pages_after-pages_before)*size);
    compare_tree(&mut db,"INDEX-SUGGESTION/tiny",1,"tiny",MULTI)?;compare_refresh(&mut db,"INDEX-SUGGESTION/refresh-32",32,"entry e",if minimum{1}else{2})?;
    Ok(())
}
