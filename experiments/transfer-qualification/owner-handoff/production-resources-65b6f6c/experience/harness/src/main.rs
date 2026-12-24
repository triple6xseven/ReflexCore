mod before;
mod after;
use rusqlite::{Connection, params};
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool,AtomicIsize,AtomicUsize,Ordering::Relaxed};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Counter;
static TRACK: AtomicBool=AtomicBool::new(false);
static CALLS: AtomicUsize=AtomicUsize::new(0);
static BYTES: AtomicUsize=AtomicUsize::new(0);
static LIVE: AtomicIsize=AtomicIsize::new(0);
static PEAK: AtomicIsize=AtomicIsize::new(0);
fn increase(n:usize,old:usize) {
    CALLS.fetch_add(1,Relaxed);
    BYTES.fetch_add(n,Relaxed);
    let delta=n as isize-old as isize;
    let live=LIVE.fetch_add(delta,Relaxed)+delta;
    PEAK.fetch_max(live,Relaxed);
}
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l); if !p.is_null() && TRACK.load(Relaxed){increase(l.size(),0)} p}
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8 {let p=System.alloc_zeroed(l); if !p.is_null() && TRACK.load(Relaxed){increase(l.size(),0)}p}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){if TRACK.load(Relaxed){LIVE.fetch_sub(l.size() as isize,Relaxed);}System.dealloc(p,l)}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let p=System.realloc(p,l,n);if !p.is_null()&&TRACK.load(Relaxed){increase(n,l.size())}p}
}
#[global_allocator] static A:Counter=Counter;
fn memory<T>(f:impl FnOnce()->T)->(T,Value){
    CALLS.store(0,Relaxed);BYTES.store(0,Relaxed);LIVE.store(0,Relaxed);PEAK.store(0,Relaxed);
    TRACK.store(true,Relaxed);let out=f();TRACK.store(false,Relaxed);
    (out,json!({"allocation_calls":CALLS.load(Relaxed),"allocated_bytes":BYTES.load(Relaxed),"peak_live_bytes":PEAK.load(Relaxed),"live_at_return_bytes":LIVE.load(Relaxed)}))
}
fn cpu_us()->f64 {
    let mut t=libc::timespec{tv_sec:0,tv_nsec:0};
    assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut t)},0);
    t.tv_sec as f64*1e6+t.tv_nsec as f64/1e3
}
fn identity(index:usize)->Value {
    let mut id=json!({
        "binding_id":"document-preview.saved-text","operation":"document.verify_saved_text",
        "version":1,"implementation":"a".repeat(64),"adapter":"winforms","adapter_version":1,
        "capability_contract_version":1,"capabilities":["owned_artifact","reopen_disk"],"verifier":"file_text",
        "verifier_version":1,"contract_sha256":"b".repeat(64),
        "environment":{"profile":"owned_nonactivating_winforms_v1","windows":[10,0,22631],"architecture":"x86_64","storage":"system_volume_ntfs"}
    });
    match index {
        0=>(),
        1=>id["environment"]=Value::Null,
        2=>id["environment"]["storage"]=json!("other_local_volume_ntfs"),
        3=>id["verifier_version"]=json!(2),
        4=>id["adapter_version"]=json!(2),
        5=>id["implementation"]=json!("f".repeat(64)),
        n=>id["contract_sha256"]=json!(format!("{n:064x}")),
    }
    id
}
fn scopes(n:usize)->(Vec<before::Identity>,Vec<after::Identity>) {
    ((0..n).map(|i|serde_json::from_value(identity(i)).unwrap()).collect(),
     (0..n).map(|i|serde_json::from_value(identity(i)).unwrap()).collect())
}
fn physical_db(pattern:&str,n:usize)->Connection {
    let mut db=Connection::open_in_memory().unwrap();
    assert_eq!(before::ddl(),after::ddl());
    db.execute_batch(before::ddl()).unwrap();
    let tx=db.transaction().unwrap();
    let states=[("running","unknown",None),("completed","verified_match",Some(12)),
                ("failed","verified_mismatch",None),("failed","unknown",None),("cancelled","unknown",None),("interrupted","unknown",None)];
    for i in 0..n {
        let q=match pattern {"repeated"=>0,"alternating"=>i%2,"grouped"=>(i/16)%8,"distinct"=>i,_=>panic!("pattern")};
        let raw=serde_json::to_string(&identity(q)).unwrap();
        let (execution,effect,readback):(&str,&str,Option<i64>)=states[i%states.len()];
        tx.execute("INSERT INTO skill_experience_v1 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                   params![format!("{i:056x}"),raw,"c".repeat(64),"d".repeat(64),if i%2==0{Some("e".repeat(40))}else{None},execution,effect,readback]).unwrap();
    }
    tx.commit().unwrap();db
}
fn loose_db()->Connection {
    let db=Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE skill_experience_v1(run,identity,proposal,executable,source_commit,execution,effect,readback_us)").unwrap();
    for i in 0..3 {
        db.execute("INSERT INTO skill_experience_v1 VALUES(?1,?2,'p','e',NULL,'completed','verified_match',12)",
                   params![format!("run-{i}"),serde_json::to_string(&identity(0)).unwrap()]).unwrap();
    }
    db
}
fn equal(db:&Connection,n:usize,detailed:bool)->Vec<Value>{
    let (a,b)=scopes(n);
    let l=before::read(db,&a,detailed).unwrap();let r=after::read(db,&b,detailed).unwrap();
    assert_eq!(l,r);assert_eq!(serde_json::to_vec(&l).unwrap(),serde_json::to_vec(&r).unwrap());r
}
fn error_eq(db:&Connection,detailed:bool)->String {
    let (a,b)=scopes(2);
    let l=before::read(db,&a,detailed).unwrap_err();let r=after::read(db,&b,detailed).unwrap_err();
    assert_eq!(l.to_string(),r.to_string());
    assert_eq!(l.downcast_ref::<rusqlite::Error>().map(|e|format!("{e:?}")),r.downcast_ref::<rusqlite::Error>().map(|e|format!("{e:?}")));
    assert_eq!(l.downcast_ref::<serde_json::Error>().map(|e|format!("{e:?}")),r.downcast_ref::<serde_json::Error>().map(|e|format!("{e:?}")));
    l.to_string()
}
#[test]
fn all_histories_all_statuses_and_detailed_json() {
    for p in ["repeated","alternating","grouped","distinct"] {
        let db=physical_db(p,256);
        for n in [0,1,2,8] {for d in [false,true]{
            let report=equal(&db,n,d);
            for row in report {
                let counted=row["compatible"]["sample_size"].as_u64().unwrap()+
                    row["compatible"]["pending"].as_u64().unwrap()+row["history_only"].as_u64().unwrap();
                assert_eq!(counted,256);
                assert_eq!(row["recent"].as_array().unwrap().len(),if d{12}else{0});
            }
        }}
    }
}
#[test]
fn retained_limit_and_recent_twelve_are_unchanged() {
    let db=physical_db("repeated",270);
    let report=equal(&db,1,true);
    assert_eq!(report[0]["recent"][0]["run_id"],format!("{:056x}",269));
    assert_eq!(report[0]["recent"][11]["run_id"],format!("{:056x}",258));
    // Identity beyond retention must not cause an error.
    db.execute("UPDATE skill_experience_v1 SET identity='{' WHERE rowid=1",[]).unwrap();
    assert_eq!(report,equal(&db,1,true));
}
#[test]
fn malformed_rows_have_exact_original_errors() {
    for cmd in [
        "UPDATE skill_experience_v1 SET identity='{' WHERE rowid=2",
        "UPDATE skill_experience_v1 SET identity=x'7B7D' WHERE rowid=2",
        "UPDATE skill_experience_v1 SET identity=CAST(x'FF' AS TEXT) WHERE rowid=2",
        "UPDATE skill_experience_v1 SET execution=x'00' WHERE rowid=2",
        "UPDATE skill_experience_v1 SET execution=CAST(x'80' AS TEXT) WHERE rowid=2",
        "UPDATE skill_experience_v1 SET effect=x'00' WHERE rowid=2",
        "UPDATE skill_experience_v1 SET effect=CAST(x'80' AS TEXT) WHERE rowid=2",
        "UPDATE skill_experience_v1 SET identity='{}' WHERE rowid=2",
        "UPDATE skill_experience_v1 SET identity=NULL WHERE rowid=2",
    ] {let db=loose_db();db.execute(cmd,[]).unwrap();for detail in [false,true] {let _=error_eq(&db,detail);}}
    let db=loose_db();db.execute("UPDATE skill_experience_v1 SET proposal=x'00' WHERE rowid=2",[]).unwrap();
    let _=equal(&db,1,false);let _=error_eq(&db,true);
}
#[test]
fn identity_cache_uses_exact_text_and_stops_before_corrupt_duplicate() {
    let db=loose_db();
    let same=serde_json::to_string_pretty(&identity(0)).unwrap();
    db.execute("UPDATE skill_experience_v1 SET identity=?1 WHERE rowid=2",[same]).unwrap();
    let reports=equal(&db,1,true);assert_eq!(reports[0]["compatible"]["verified_matches"],3);
    let mut invalid=identity(0);invalid["unknown_field"]=json!(true);
    db.execute("UPDATE skill_experience_v1 SET identity=?1 WHERE rowid=2",[invalid.to_string()]).unwrap();
    let _=error_eq(&db,true);
}
#[test]
fn next_inspection_observes_changed_identity_and_scope() {
    let db=physical_db("repeated",16);let initial=equal(&db,3,true);
    db.execute("UPDATE skill_experience_v1 SET identity=?1 WHERE rowid=16",[identity(5).to_string()]).unwrap();
    let changed=equal(&db,3,true);assert_ne!(initial,changed);
    assert_eq!(changed[0]["history_by_reason"]["different_implementation"],1);
    let (a,b)=scopes(8);
    assert_eq!(before::read(&db,&a[3..],false).unwrap(),after::read(&db,&b[3..],false).unwrap());
    db.execute("UPDATE skill_experience_v1 SET identity='{' WHERE rowid=16",[]).unwrap();
    let _=error_eq(&db,false);
}
#[test]
fn read_only_query_never_modifies_original_storage() {
    let db=physical_db("grouped",256);
    let before_count=db.total_changes();
    for _ in 0..4{let _=equal(&db,8,true);}
    assert_eq!(db.total_changes(),before_count);
}

fn stats(mut v:Vec<f64>)->Value {
    let raw=v.clone();v.sort_by(|x,y|x.total_cmp(y));let n=v.len();let median=(v[(n-1)/2]+v[n/2])/2.;
    json!({"samples_us":raw,"p50_us":median,"p95_us":v[(0.95*n as f64).ceil() as usize-1],"min_us":v[0],"max_us":v[n-1]})
}
fn bench() {
    let mut result=Vec::new();
    for pattern in ["repeated","alternating","grouped","distinct"] {
        let db=physical_db(pattern,256);
        for count in [1,8] {
            let (a,b)=scopes(count);
            for detailed in [false,true] {
                let expected=equal(&db,count,detailed);
                for _ in 0..5{assert_eq!(before::read(&db,&a,detailed).unwrap(),expected);assert_eq!(after::read(&db,&b,detailed).unwrap(),expected);}
                let mut wall=[Vec::new(),Vec::new()];let mut cpu=[Vec::new(),Vec::new()];
                for i in 0..40 {
                    for j in if i%2==0{[0,1]}else{[1,0]} {
                        let c=cpu_us();let t=Instant::now();
                        let x=if j==0{before::read(&db,&a,detailed).unwrap()}else{after::read(&db,&b,detailed).unwrap()};
                        let w=t.elapsed().as_secs_f64()*1e6;let elapsed_cpu=cpu_us()-c;
                        assert_eq!(x,expected);wall[j].push(w);cpu[j].push(elapsed_cpu);
                    }
                }
                let (x,m0)=memory(||before::read(&db,&a,detailed).unwrap());assert_eq!(x,expected);drop(x);
                let (x,m1)=memory(||after::read(&db,&b,detailed).unwrap());assert_eq!(x,expected);drop(x);
                result.push(json!({"pattern":pattern,"scopes":count,"detailed":detailed,"rows":256,
                    "identity_decodes_from_fixed_sequence":{"before":256,"after":match pattern{"repeated"=>1,"grouped"=>16,_=>256}},
                    "before":{"wall":stats(wall[0].clone()),"cpu":stats(cpu[0].clone()),"alloc":m0},
                    "after":{"wall":stats(wall[1].clone()),"cpu":stats(cpu[1].clone()),"alloc":m1}}));
            }
        }
    }
    println!("{}",serde_json::to_string_pretty(&json!({"sqlite":rusqlite::version(),"mode":"release, same generated SQLite database, 5 warmup/40 alternating AB/BA per arm, Rust allocator instrumentation separately; excludes SQLite C allocations","results":result})).unwrap());
}
fn main(){bench()}
