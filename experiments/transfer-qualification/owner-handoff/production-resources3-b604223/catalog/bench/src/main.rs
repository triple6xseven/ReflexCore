use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::hint::black_box;
use serde_json::json;
mod candidate;
static LIVE: AtomicUsize=AtomicUsize::new(0);
static PEAK: AtomicUsize=AtomicUsize::new(0);
static CALLS: AtomicUsize=AtomicUsize::new(0);
static BYTES: AtomicUsize=AtomicUsize::new(0);
fn add(n:usize){let v=LIVE.fetch_add(n,Relaxed)+n; PEAK.fetch_max(v,Relaxed);CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);}
struct A;
unsafe impl GlobalAlloc for A {
 unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){add(l.size());}p}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let p=System.realloc(p,l,n);if !p.is_null(){LIVE.fetch_sub(l.size(),Relaxed);add(n);}p}
}
#[global_allocator] static ALLOC:A=A;
type R=Result<Option<candidate::Directory>,Box<dyn std::error::Error>>;
fn same(b:&[u8]) {
 let a=candidate::previous(b);let c=candidate::parse_directory(b);
 match (a,c){(Ok(a),Ok(c))=>assert_eq!(a,c),(Err(a),Err(c))=>assert_eq!(a.to_string(),c.to_string(),"{:?}",String::from_utf8_lossy(b)),(a,c)=>panic!("{:?} {:?} {:?}",a,c,String::from_utf8_lossy(b))}
}
fn fixture(n:usize, seed:usize)->Vec<u8> {
 let routes:Vec<_>=(0..n).map(|i|json!({"component":(["bridge","mcp","universal"][i%3]),"topic":format!("synthetic-topic-{seed}-{i}"),"shard":"fixture", "keys":[format!("src/fixture/{i}.rs"),"local software testing","review"],"record_ids":[format!("case-{i}-01"),format!("case-{i}-02")]})).collect();
 serde_json::to_vec(&json!({"schema":2,"routes":routes})).unwrap()
}
fn clock()->u64{unsafe{let mut ts:libc::timespec=std::mem::zeroed();assert_eq!(libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID,&mut ts),0);ts.tv_sec as u64*1_000_000_000+ts.tv_nsec as u64}}
fn measure(f:fn(&[u8])->R,p:&[u8],reps:usize)->(usize,usize,usize,u64,u64) {
 let base=LIVE.load(Relaxed);PEAK.store(base,Relaxed);CALLS.store(0,Relaxed);BYTES.store(0,Relaxed);drop(black_box(f(black_box(p))));
 let alloc=CALLS.load(Relaxed);let bytes=BYTES.load(Relaxed);let peak=PEAK.load(Relaxed)-base;
 let mut times=Vec::with_capacity(reps);
 for _ in 0..reps {let t=clock();drop(black_box(f(black_box(p))));times.push(clock()-t);}
 times.sort_unstable();(alloc,bytes,peak,times[reps/2],times[(reps*95/100).min(reps-1)])
}
fn main(){
 for i in 0..512 {let b=fixture(i%65,i);same(&b);}
 for s in ["{}", "[]", "null", "true", "1", "[2,[]]", "{\"schema\":2,\"routes\":[]}", "{\"schema\":1,\"records\":[]}", "{\"schema\":2,\"schema\":1,\"routes\":[]}", "{\"schema\":1,\"schema\":2,\"routes\":[]}", "{\"schema\":2,\"routes\":[],\"x\":1}", "{\"schema\":3,\"routes\":[]}", "{\"schema\":2.0,\"routes\":[]}", "{\"schema\":2,\"routes\":null}", "{\"schema\":2,\"routes\":[[\"universal\",\"t\",\"s\",[],[]]]}", "{\"schema\":2,\"routes\":[{\"component\":\"u\",\"topic\":\"t\",\"shard\":\"s\",\"keys\":[\"\u{1f680}\\\"\\\\\n\"],\"record_ids\":[]}]}","{\"schema\":2,\"routes\":[],\"x\":1e999}", "{\"schema\":1,\"records\":[1e999]}"] {same(s.as_bytes());}
 same(&fixture(513,0));let b=fixture(4,0);let mut m=b.clone();
 for i in 0..b.len(){for v in [0u8, b'{',b'[',b'0',b'2',b'"',b'\\',b'\n',0xff] {m[i]=v;same(&m);}m[i]=b[i];}
 for i in 0..b.len(){same(&b[..i]);}
 for depth in [10,100,127,128,129,200] {let p=format!("{{\"schema\":1,\"records\":{}0{}}}", "[".repeat(depth),"]".repeat(depth));same(p.as_bytes());}
 println!("valid=512, explicit=18, mutations={}, truncations={}, depth=6, excess=1",b.len()*9,b.len());
 println!("shape,wire,old_alloc,old_bytes,old_peak,old_p50_ns,old_p95_ns,new_alloc,new_bytes,new_peak,new_p50_ns,new_p95_ns");
 let fixtures=[("routes0",fixture(0,0)),("routes1",fixture(1,0)),("routes32",fixture(32,0)),("routes128",fixture(128,0)),("routes288",fixture(288,0)),("legacy",serde_json::to_vec(&json!({"schema":1,"records":(0..64).map(|i|json!({"id":i,"text":"fixture"})).collect::<Vec<_>>()})).unwrap()),("malformed",b"{\"schema\":2,\"routes\":null}".to_vec())];
 for (name,p) in fixtures {let reps=if p.len()>10000{300}else{1200};let a=measure(candidate::previous,&p,reps);let c=measure(candidate::parse_directory,&p,reps);println!("{name},{},{},{},{},{},{},{},{},{},{},{}",p.len(),a.0,a.1,a.2,a.3,a.4,c.0,c.1,c.2,c.3,c.4);}
}
