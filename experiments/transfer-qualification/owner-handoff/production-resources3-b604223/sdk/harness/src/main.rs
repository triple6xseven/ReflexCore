mod skill_registry;
mod task_integrity;
use skill_registry::admission as sdk;
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::alloc::{GlobalAlloc, Layout,System};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool,AtomicIsize,AtomicUsize,Ordering::Relaxed};
use std::time::Instant;
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;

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

const EXAMPLE:&[u8]=include_bytes!("example.json");
fn template()->Value{serde_json::from_slice(EXAMPLE).unwrap()}
fn id(i:usize)->String{format!("audit.pkg{i:02}")}
fn graph(pattern:&str,n:usize)->Value{
    let t=template();let mut out=Vec::new();
    for i in 0..n {
        let mut p=t["packages"][i%2].clone();
        p["id"]=json!(id(i));
        p["skill"]["id"]=json!(format!("audit.skill{i:02}"));
        p["provenance"]["source_revision"]=json!(format!("{i:040x}"));
        let deps:Vec<usize>=match pattern{
            "none"=>vec![],
            "chain" if i>0=>vec![i-1],
            "chain"=>vec![],
            "dense"=>(i.saturating_sub(4)..i).collect(),
            _=>panic!("pattern"),
        };
        p["dependencies"]=json!(deps.iter().map(|j|json!({"id":id(*j),"version":1})).collect::<Vec<_>>());
        out.push(p);
    }
    json!({"schema":t["schema"],"packages":out})
}
fn graph_counts(value:&Value)->(usize,usize){
    let packages=value["packages"].as_array().unwrap();
    (packages.len(),packages.iter().map(|p|p["dependencies"].as_array().unwrap().len()).sum())
}
fn encode(v:&Value)->Vec<u8>{serde_json::to_vec(v).unwrap()}
fn exact_raw(raw:&[u8])->(Value,BTreeMap<String,String>){
    let left=sdk::report(false,raw).unwrap();let right=sdk::report(true,raw).unwrap();
    assert_eq!(left,right);
    assert_eq!(serde_json::to_vec(&left).unwrap(),serde_json::to_vec(&right).unwrap());
    for (id,contract) in right.0.as_object().unwrap(){
        // Independently hash the exact canonical serialized Value (not raw
        // struct field order) and check every dependency edge's target pin.
        assert_eq!(right.1[id],format!("{:x}",Sha256::digest(serde_json::to_vec(contract).unwrap())));
        for dep in contract["dependencies"].as_array().unwrap(){
            let dest=dep["package"]["id"].as_str().unwrap();
            assert_eq!(dep["contract_sha256"].as_str().unwrap(),right.1[dest]);
        }
    }
    right
}
fn exact(v:&Value)->(Value,BTreeMap<String,String>){exact_raw(&encode(v))}
fn rejected(raw:&[u8])->String {
    let a=sdk::report(false,raw).unwrap_err();let b=sdk::report(true,raw).unwrap_err();
    assert_eq!(a.to_string(),b.to_string());a.to_string()
}
#[test]
fn actual_example_and_dense_graph_exact_canonical_hashes() {
    exact_raw(EXAMPLE);
    for pattern in ["none","chain","dense"]{for n in 1..=8{
        let mut v=graph(pattern,n);
        let original=exact(&v);
        v["packages"].as_array_mut().unwrap().reverse();
        assert_eq!(original,exact(&v));
    }}
}
#[test]
fn many_generated_dags_preserve_every_pin_and_output_order() {
    let mut x=0x65b6f6cc73829d8c_u64;
    let mut rand=||{x=x.wrapping_mul(6364136223846793005).wrapping_add(1);(x>>32)as usize};
    for _ in 0..512 {
        let n=1+rand()%8;let mut v=graph("none",n);
        for i in 0..n {
            let mut d:Vec<_>=(0..i).filter(|_|rand()%2==0).take(4).collect();
            d.sort_unstable();
            v["packages"][i]["dependencies"]=json!(d.iter().map(|j|json!({"id":id(*j),"version":1})).collect::<Vec<_>>());
        }
        let expected=exact(&v);
        let a=v["packages"].as_array_mut().unwrap();
        for i in (1..a.len()).rev(){a.swap(i,rand()%(i+1));}
        assert_eq!(expected,exact(&v));
    }
}
#[test]
fn changed_input_recomputes_transitive_closure_and_no_cross_bundle_cache() {
    for pattern in ["dense","none"]{
        let mut g=graph(pattern,8);let old=exact(&g);
        g["packages"][0]["provenance"]["source_revision"]=json!("f".repeat(40));
        let new=exact(&g);
        for i in 0..8 {
            assert_eq!(old.1[&id(i)]!=new.1[&id(i)],i==0||pattern=="dense");
        }
        let mut cycle=g.clone();
        cycle["packages"][0]["dependencies"]=json!([{"id":id(7),"version":1}]);
        cycle["packages"][7]["dependencies"]=json!([{"id":id(0),"version":1}]);
        assert_eq!(rejected(&encode(&cycle)),"SDK package dependency cycle");
        assert_eq!(exact(&g),new);
    }
}
#[test]
fn missing_wrong_version_and_duplicate_or_cyclic_graph_errors_unchanged() {
    let g=graph("dense",8);
    // Last package is reached after earlier dependencies were already resolved.
    let mut v=g.clone();v["packages"][7]["dependencies"][0]["version"]=json!(9);
    assert_eq!(rejected(&encode(&v)),"Missing or incompatible SDK package dependency version");
    let mut v=g.clone();v["packages"][7]["dependencies"][0]["id"]=json!("audit.pkg02-missing");
    // Make sorted and absent identity.
    v["packages"][7]["dependencies"][0]["id"]=json!("audit.pkg02");
    v["packages"][2]["id"]=json!("audit.replaced");
    let _=rejected(&encode(&v));
    let mut v=g.clone();v["packages"][7]["id"]=v["packages"][0]["id"].clone();
    assert_eq!(rejected(&encode(&v)),"Duplicate SDK package or skill identity");
    let mut v=g.clone();v["packages"][7]["skill"]["id"]=v["packages"][0]["skill"]["id"].clone();
    assert_eq!(rejected(&encode(&v)),"Duplicate SDK package or skill identity");
    let mut v=g.clone();v["packages"][7]["dependencies"].as_array_mut().unwrap().reverse();
    assert_eq!(rejected(&encode(&v)),"Dependencies must have unique identities in sorted order");
    let mut v=g.clone();v["packages"][7]["dependencies"][1]=v["packages"][7]["dependencies"][0].clone();
    assert_eq!(rejected(&encode(&v)),"Dependencies must have unique identities in sorted order");
    let mut v=g.clone();v["packages"][0]["dependencies"]=json!([{"id":id(0),"version":1}]);
    assert_eq!(rejected(&encode(&v)),"SDK package dependency cycle");
    let mut v=g.clone();v["packages"][0]["dependencies"]=json!([{"id":id(1),"version":1}]);
    assert_eq!(rejected(&encode(&v)),"SDK package dependency cycle");
    let mut v=g.clone();v["packages"][7]["dependencies"]=json!((0..5).map(|i|json!({"id":id(i),"version":1})).collect::<Vec<_>>());
    assert_eq!(rejected(&encode(&v)),"Dependencies must have unique identities in sorted order");
}
#[test]
fn untrusted_capability_verifier_binding_and_resource_errors_unchanged() {
    let g=graph("dense",8);
    for (k,v) in [
        ("verifier",json!({"id":"foreign","version":1})),
        ("binding",json!({"adapter":"notepad","adapter_version":1,"contract_version":1,"backend":"owned_foreground_editor"})),
        ("capabilities",json!(["reopen_disk"])),
        ("capabilities",json!(["owned_artifact","reopen_disk","observe_motion"])),
        ("restrictions",json!({"owned_fixture_only":true,"nonactivating":true,"trials_per_run":3,"max_artifact_bytes":4096})),
        ("restrictions",json!({"owned_fixture_only":true,"nonactivating":false,"trials_per_run":1,"max_artifact_bytes":4096})),
        ("restrictions",json!({"owned_fixture_only":true,"nonactivating":true,"trials_per_run":1,"max_artifact_bytes":4097})),
        ("preconditions",json!(["foreground_application"])),
        ("operation",json!({"id":"artifact.verify_saved_text","version":2})),
        ("outputs",json!(["fake"])),
        ("script",json!("unsupported")),
    ]{let mut bad=g.clone();bad["packages"][7]["skill"][k]=v;let _=rejected(&encode(&bad));}
    let mut v=g.clone();v["packages"][7]["skill"]["id"]=json!("artifact.verify_saved_text");
    let _=rejected(&encode(&v));
    let mut v=g.clone();v["packages"][7]["provenance"]["source_revision"]=json!("h".repeat(40));
    let _=rejected(&encode(&v));
    let mut v=g.clone();v["schema"]=json!("other");
    let _=rejected(&encode(&v));
    let _=rejected(&vec![b' ';32769]);
    let _=rejected(br#"{"schema":"reflexcore.skill-package-bundle.v1","schema":"other","packages":[]}"#);
    let mut v=g.clone();v["packages"]=json!([]);
    let _=rejected(&encode(&v));
}
#[cfg(feature="digest-count")]
#[test]
fn exact_digest_calls_reduce_per_dag_edges() {
    for pattern in ["none","chain","dense"] {for n in 1..=8 {
        let g=graph(pattern,n);let (n,e)=graph_counts(&g);let b=encode(&g);
        assert_eq!(sdk::count(false,&b).unwrap(),(n,n+e));
        assert_eq!(sdk::count(true,&b).unwrap(),(n,n));
        if n==8{println!("{pattern}: {e} edges, digest calls {} -> {n}",n+e);}
    }}
}
fn stats(mut v:Vec<f64>)->Value{let raw=v.clone();v.sort_by(|x,y|x.total_cmp(y));let n=v.len();json!({"samples_us":raw,"p50_us":(v[(n-1)/2]+v[n/2])/2.,"p95_us":v[(0.95*n as f64).ceil()as usize-1],"min_us":v[0],"max_us":v[n-1]})}
fn bench(){
    let mut results=Vec::new();
    let mut data=vec![("actual-example",EXAMPLE.to_vec()),("one-package",encode(&graph("none",1))),("eight-disconnected",encode(&graph("none",8))),("eight-chain",encode(&graph("chain",8))),("eight-dense",encode(&graph("dense",8)))];
    for (pattern,bytes) in data.drain(..){
        exact_raw(&bytes);
        let value:Value=serde_json::from_slice(&bytes).unwrap();let(n,e)=graph_counts(&value);
        let run=|optimized|sdk::run(optimized,black_box(bytes.as_slice())).unwrap();
        for _ in 0..5{assert_eq!(run(false),n);assert_eq!(run(true),n);}
        let mut wall=[Vec::new(),Vec::new()];let mut cpu=[Vec::new(),Vec::new()];
        for i in 0..40{for j in if i%2==0{[0,1]}else{[1,0]}{
            let c=cpu_us();let t=Instant::now();let x=black_box(run(j==1));let w=t.elapsed().as_secs_f64()*1e6;let c2=cpu_us();
            assert_eq!(x,n);wall[j].push(w);cpu[j].push(c2-c);
        }}
        let(x,m0)=memory(||run(false));assert_eq!(x,n);
        let(x,m1)=memory(||run(true));assert_eq!(x,n);
        results.push(json!({"pattern":pattern,"packages":n,"edges":e,"manifest_bytes":bytes.len(),"fingerprints_from_verified_count":{"before":n+e,"after":n},
            "before":{"wall":stats(wall[0].clone()),"cpu":stats(cpu[0].clone()),"alloc":m0},
            "after":{"wall":stats(wall[1].clone()),"cpu":stats(cpu[1].clone()),"alloc":m1}}));
    }
    println!("{}",serde_json::to_string_pretty(&json!({"benchmark":"release, same manifest bytes, exact native saved-text metadata/contract validation; 5 warmup, 40 AB/BA samples; heap measured separately, digest counter compiled out","results":results})).unwrap());
}
fn main(){bench()}
