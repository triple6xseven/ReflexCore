mod agent;
mod flow;
use agent::{Fixture,MemoryFixture};
use flow::{Inputs,KnownPin};
use serde::Serialize;
use serde_json::{json,Value};
use sha2::{Sha256,Digest};
use std::alloc::{GlobalAlloc,Layout,System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool,AtomicIsize,AtomicUsize,Ordering::Relaxed};
use std::time::Instant;

type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
const EXAMPLE:&str=include_str!("example.json");
struct Counter;
static TRACK:AtomicBool=AtomicBool::new(false);
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
static LIVE:AtomicIsize=AtomicIsize::new(0);
static PEAK:AtomicIsize=AtomicIsize::new(0);
fn increase(n:usize,old:usize){CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);let d=n as isize-old as isize;let live=LIVE.fetch_add(d,Relaxed)+d;PEAK.fetch_max(live,Relaxed);}
unsafe impl GlobalAlloc for Counter{
    unsafe fn alloc(&self,l:Layout)->*mut u8{let p=System.alloc(l);if !p.is_null()&&TRACK.load(Relaxed){increase(l.size(),0)}p}
    unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8{let p=System.alloc_zeroed(l);if !p.is_null()&&TRACK.load(Relaxed){increase(l.size(),0)}p}
    unsafe fn dealloc(&self,p:*mut u8,l:Layout){if TRACK.load(Relaxed){LIVE.fetch_sub(l.size() as isize,Relaxed);}System.dealloc(p,l)}
    unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let p=System.realloc(p,l,n);if !p.is_null()&&TRACK.load(Relaxed){increase(n,l.size())}p}
}
#[global_allocator]static A:Counter=Counter;
fn memory<T>(f:impl FnOnce()->T)->(T,Value){CALLS.store(0,Relaxed);BYTES.store(0,Relaxed);LIVE.store(0,Relaxed);PEAK.store(0,Relaxed);TRACK.store(true,Relaxed);let out=f();TRACK.store(false,Relaxed);(out,json!({"allocation_calls":CALLS.load(Relaxed),"allocated_bytes":BYTES.load(Relaxed),"peak_live_bytes":PEAK.load(Relaxed),"live_at_return_bytes":LIVE.load(Relaxed)}))}
fn cpu_us()->f64{let mut t=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut t)},0);t.tv_sec as f64*1e6+t.tv_nsec as f64/1e3}
fn path(i:usize)->String{format!("examples/document-check-{i}.json")}
fn graph(n:usize,guarded:bool,text:usize)->Fixture{
    let mut skills=Vec::new();let mut states=serde_json::Map::new();
    for i in 0..n{skills.push(json!({"id":format!("document-{i}"),"from":format!("state-{i}"),"to":format!("state-{}",i+1),"flow":path(i),"cost":10+i%100,"version":1}));}
    let mut v=json!({"schema":if guarded{"reflexcore.goal.v2"}else{"reflexcore.goal.v1"},"name":"document-verify","initial_state":"state-0","goal_state":format!("state-{n}"),"skills":skills});
    if guarded{
        let prefix="задача \"ok\"\\\n🙂 ";
        for i in 0..=n{
            let value=if text>=prefix.len(){format!("{prefix}{}","x".repeat(text-prefix.len()))}else{"x".repeat(text)};
            states.insert(format!("state-{i}"),json!({"automation_id":"document-status","equals":value}));
        }
        v["guard"]=json!({"window":"Owned document — проверка","states":states});
    }
    let raw=v.to_string();assert!(raw.len()<=2*1024*1024);
    Fixture::new(&raw).unwrap()
}
fn exact(f:&Fixture){
    let raw=f.serialized();
    let expected=Sha256::digest(&raw).to_vec();
    assert_eq!(f.goal_key(false).unwrap(),expected);
    assert_eq!(f.goal_key(true).unwrap(),expected);
    let b=f.keys(false).unwrap();let a=f.keys(true).unwrap();
    assert_eq!(a,b);
    for (i,key) in a.iter().enumerate(){assert_eq!(key,&f.exact_legacy_skill_key(i));}
    assert_eq!(f.key_batch(false).unwrap(),f.key_batch(true).unwrap());
}
#[test]
fn exact_goal_and_all_skill_hashes_for_valid_bounded_documents(){
    exact(&Fixture::new(EXAMPLE).unwrap());
    for (n,g,t) in [(1,false,0),(64,false,0),(2048,false,0),(64,true,32),(256,true,4096),(2048,true,512)]{exact(&graph(n,g,t));}
}
#[test]
fn domain_version_context_cost_order_and_flow_identity_unchanged(){
    let g=graph(3,true,128);let initial=g.keys(false).unwrap();
    let mut c=g.clone_fixture();c.change_cost(0,100);c.change_flow(0,"examples/new-document.json".into());
    exact(&c);assert_eq!(initial,c.keys(true).unwrap());assert_ne!(g.goal_key(true).unwrap(),c.goal_key(true).unwrap());
    c.reverse();exact(&c);let mut rev=initial.clone();rev.reverse();assert_eq!(rev,c.keys(true).unwrap());
    let mut raw:Value=serde_json::from_slice(&g.serialized()).unwrap();
    raw["skills"][0]["version"]=json!(2);let v=Fixture::new(&raw.to_string()).unwrap();exact(&v);assert_ne!(v.keys(true).unwrap()[0],initial[0]);
    raw["skills"][0]["version"]=json!(1);raw["guard"]["window"]=json!("Another owned document");
    let v=Fixture::new(&raw.to_string()).unwrap();exact(&v);assert_ne!(v.keys(true).unwrap()[0],initial[0]);
    raw["guard"]["window"]=json!("Owned document — проверка");raw["guard"]["states"]["state-0"]["equals"]=json!("changed predicate");
    let v=Fixture::new(&raw.to_string()).unwrap();exact(&v);assert_ne!(v.keys(true).unwrap()[0],initial[0]);
    let raw:Value=serde_json::from_str(EXAMPLE).unwrap();let a=Fixture::new(&raw.to_string()).unwrap();let mut b=raw;b["skills"][0]["version"]=json!(1);let b=Fixture::new(&b.to_string()).unwrap();
    assert_eq!(a.keys(true).unwrap(),b.keys(true).unwrap());assert_ne!(a.goal_key(true).unwrap(),b.goal_key(true).unwrap());
}
fn pins()->Inputs{
    let mut p=Inputs::default();
    p.entries.insert(path(0),KnownPin::Verified([1;32]));
    p.entries.insert(path(1),KnownPin::Verified([2;32]));
    p.entries.insert(path(2),KnownPin::Unverified);
    p
}
#[test]
fn actual_sql_legacy_fallback_decay_flow_change_and_pin_gating() {
    let g=graph(3,false,0);
    let mut a=MemoryFixture::new(&g,false).unwrap();let mut b=MemoryFixture::new(&g,true).unwrap();
    for m in [&mut a,&mut b]{m.seed_legacy(0,&[1;32],3,6).unwrap();m.seed_legacy(1,&[2;32],0,4).unwrap();m.seed_legacy(2,&[3;32],0,7).unwrap();}
    let compare=|a:&MemoryFixture,b:&MemoryFixture,g:&Fixture,p:fn()->Inputs|{
        let(mut x,mut y)=(g.clone_fixture(),g.clone_fixture());let(mut i,mut j)=(p(),p());
        a.apply(&mut x,&mut i).unwrap();b.apply(&mut y,&mut j).unwrap();
        assert_eq!(a.rows().unwrap(),b.rows().unwrap());
        assert_eq!(x.costs(),y.costs());assert_eq!(i.calls,j.calls);(x.costs(),i.calls)
    };
    let (costs,calls)=compare(&a,&b,&g,pins);
    assert_eq!(costs,vec![25,55,12]);assert_eq!(calls,vec![path(0),path(1),path(2)]);
    for m in [&mut a,&mut b]{m.record(&g,0,&[1;32],false).unwrap();}
    let (costs,_)=compare(&a,&b,&g,pins);assert_eq!(costs[0],27);
    for i in 0..80{for m in [&mut a,&mut b]{m.record(&g,0,&[1;32],i%3==0).unwrap();}}
    let _=compare(&a,&b,&g,pins);
    for m in [&mut a,&mut b]{m.record(&g,0,&[9;32],true).unwrap();}
    let (costs,calls)=compare(&a,&b,&g,pins);
    assert_eq!(costs[0],10);assert!(!calls.contains(&path(0))); // preferred row misses=0 suppresses legacy fallback
    let mut failed=g.clone_fixture();failed.change_flow(1,"examples/missing.json".into());
    let (costs,calls)=compare(&a,&b,&failed,pins);assert_eq!(costs[1],11);assert!(calls.contains(&"examples/missing.json".to_owned()));
    let mut changed=g.clone_fixture();changed.change_flow(1,path(0)); // pin returns [1;32], legacy flow key mismatch
    // Goal legacy hash remains original in Memory; changed flow must not earn penalty.
    let (costs,_)=compare(&a,&b,&changed,pins);assert_eq!(costs[1],11);
}
#[test]
fn actual_sql_malformed_history_and_transaction_failure_preserve_errors() {
    let g=graph(2,false,0);let keys=g.keys(false).unwrap();
    for field in ["flow","passes","misses"]{
        let a=MemoryFixture::new(&g,false).unwrap();let b=MemoryFixture::new(&g,true).unwrap();
        for m in [&a,&b]{m.seed_legacy(0,&[1;32],0,1).unwrap();m.bad_row(&keys[1],0,field).unwrap();}
        let (mut x,mut y)=(g.clone_fixture(),g.clone_fixture());let(mut i,mut j)=(pins(),pins());
        let e=a.apply(&mut x,&mut i).unwrap_err();let f=b.apply(&mut y,&mut j).unwrap_err();
        assert_eq!(e.to_string(),f.to_string());
        assert_eq!(e.downcast_ref::<rusqlite::Error>().map(|v|format!("{v:?}")),f.downcast_ref::<rusqlite::Error>().map(|v|format!("{v:?}")));
        assert_eq!(x.costs(),y.costs());assert_eq!(i.calls,j.calls);assert_eq!(i.calls,vec![path(0)]);
    }
    let mut a=MemoryFixture::new(&g,false).unwrap();let mut b=MemoryFixture::new(&g,true).unwrap();
    for m in [&mut a,&mut b]{m.seed_legacy(0,&[1;32],1,2).unwrap();m.abort_record().unwrap();}
    let before=a.rows().unwrap();
    let e=a.record(&g,0,&[1;32],false).unwrap_err();let f=b.record(&g,0,&[1;32],false).unwrap_err();
    assert_eq!(e.to_string(),f.to_string());assert_eq!(a.rows().unwrap(),before);assert_eq!(b.rows().unwrap(),before);
}
#[test]
fn actual_retention_and_stored_blob_bytes_exact(){
    let g=graph(1,false,0);let mut a=MemoryFixture::new(&g,false).unwrap();let mut b=MemoryFixture::new(&g,true).unwrap();
    for i in 0..300{
        let mut v=g.clone_fixture();v.change_id(0,format!("document-key-{i}"));
        for m in [&mut a,&mut b]{m.record(&v,0,&[1;32],i%2==0).unwrap();}
    }
    let rows=a.rows().unwrap();assert_eq!(rows,b.rows().unwrap());assert_eq!(rows.len(),256);
    assert!(rows.iter().all(|(key,slot,flow,_,_,_)|key.len()==32&&*slot==0&&flow==&[1;32]));
}
#[test]
fn partial_serializer_error_returns_no_key_and_same_error(){
    struct Bad;
    impl Serialize for Bad{
        fn serialize<S:serde::Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{
            use serde::ser::SerializeSeq;
            let mut seq=s.serialize_seq(Some(2))?;seq.serialize_element("emitted-prefix")?;
            Err(serde::ser::Error::custom("owned deliberate serialization error"))
        }
    }
    let a=agent::serializer_error(&Bad,false).unwrap_err();let b=agent::serializer_error(&Bad,true).unwrap_err();
    assert_eq!(a.to_string(),b.to_string());assert_eq!(a.is::<serde_json::Error>(),b.is::<serde_json::Error>());
}
fn stats(mut v:Vec<f64>)->Value{let raw=v.clone();v.sort_by(|x,y|x.total_cmp(y));let n=v.len();json!({"samples_us":raw,"p50_us":(v[(n-1)/2]+v[n/2])/2.,"p95_us":v[(0.95*n as f64).ceil()as usize-1],"min_us":v[0],"max_us":v[n-1]})}
fn bench(){
    let goals=[("actual-example",Fixture::new(EXAMPLE).unwrap()),("unguarded-2048",graph(2048,false,0)),("guarded-64",graph(64,true,32)),("guarded-256-long",graph(256,true,4096)),("guarded-2048",graph(2048,true,512))];
    let mut results=Vec::new();
    for(name,g)in goals{
        exact(&g);
        for op in ["goal-key","all-skill-keys","apply-empty-routes"]{
            let batch=if g.len()==1{512}else if g.len()==64&&op!="apply-empty-routes"{32}else{2};
            let memories=[MemoryFixture::new(&g,false).unwrap(),MemoryFixture::new(&g,true).unwrap()];
            let mut apply_goals=[g.clone_fixture(),g.clone_fixture()];
            let mut inputs=[Inputs::default(),Inputs::default()];
            let mut run=|j:usize|->u64{
                match op{
                    "goal-key"=>{let v=black_box(g.goal_key(j==1).unwrap());u64::from_le_bytes(v[..8].try_into().unwrap())},
                    "all-skill-keys"=>black_box(g.key_batch(j==1).unwrap()),
                    _=>{memories[j].apply(black_box(&mut apply_goals[j]),&mut inputs[j]).unwrap();0}
                }
            };
            let expected=run(0);assert_eq!(run(1),expected);
            for _ in 0..5{assert_eq!(run(0),expected);assert_eq!(run(1),expected);}
            let mut wall=[Vec::new(),Vec::new()];let mut cpu=[Vec::new(),Vec::new()];
            for i in 0..30{for j in if i%2==0{[0,1]}else{[1,0]}{
                let c=cpu_us();let t=Instant::now();
                for _ in 0..batch{assert_eq!(run(j),expected);}
                wall[j].push(t.elapsed().as_secs_f64()*1e6/batch as f64);cpu[j].push((cpu_us()-c)/batch as f64);
            }}
            let(x,m0)=memory(||run(0));assert_eq!(x,expected);
            let(x,m1)=memory(||run(1));assert_eq!(x,expected);
            assert_eq!(apply_goals[0].costs(),g.costs());assert_eq!(apply_goals[1].costs(),g.costs());assert!(inputs.iter().all(|i|i.calls.is_empty()));
            results.push(json!({"fixture":name,"operation":op,"skills":g.len(),"serialized_goal_bytes":g.serialized().len(),"calls_per_sample":batch,
            "before":{"wall":stats(wall[0].clone()),"cpu":stats(cpu[0].clone()),"alloc":m0},"after":{"wall":stats(wall[1].clone()),"cpu":stats(cpu[1].clone()),"alloc":m1}}));
        }
    }
    println!("{}",serde_json::to_string_pretty(&json!({"sqlite":rusqlite::version(),"benchmark":"release, same generated valid goal values, 5 warmup and 30 AB/BA CPU/wall samples per arm; Rust allocator separately, excludes SQLite C allocations; apply uses real empty routes DB and no pin calls","results":results})).unwrap());
}
fn main(){bench()}
