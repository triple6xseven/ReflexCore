#![allow(dead_code)]
mod baseline;mod direct;mod candidate;
use serde_json::{json,Value};
use std::hint::black_box;
#[cfg(feature="count-alloc")]
mod tracked{
    use std::{alloc::{GlobalAlloc,Layout,System},sync::atomic::{AtomicUsize,AtomicBool,Ordering::Relaxed}};
    static ON:AtomicBool=AtomicBool::new(false);static LIVE:AtomicUsize=AtomicUsize::new(0);
    static PEAK:AtomicUsize=AtomicUsize::new(0);static COUNT:AtomicUsize=AtomicUsize::new(0);static TOTAL:AtomicUsize=AtomicUsize::new(0);
    pub struct Alloc;
    fn add(n:usize){let now=LIVE.fetch_add(n,Relaxed)+n;if ON.load(Relaxed){PEAK.fetch_max(now,Relaxed);COUNT.fetch_add(1,Relaxed);TOTAL.fetch_add(n,Relaxed);}}
    unsafe impl GlobalAlloc for Alloc{
        unsafe fn alloc(&self,l:Layout)->*mut u8{let p=unsafe{System.alloc(l)};if !p.is_null(){add(l.size());}p}
        unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8{let p=unsafe{System.alloc_zeroed(l)};if !p.is_null(){add(l.size());}p}
        unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);unsafe{System.dealloc(p,l)}}
        unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let q=unsafe{System.realloc(p,l,n)};if !q.is_null(){LIVE.fetch_sub(l.size(),Relaxed);add(n);}q}
    }
    pub fn measure(f:impl FnOnce())->[usize;3]{let base=LIVE.load(Relaxed);PEAK.store(base,Relaxed);COUNT.store(0,Relaxed);TOTAL.store(0,Relaxed);ON.store(true,Relaxed);f();ON.store(false,Relaxed);[PEAK.load(Relaxed).saturating_sub(base),COUNT.load(Relaxed),TOTAL.load(Relaxed)]}
}
#[cfg(feature="count-alloc")]
#[global_allocator]
static ALLOC:tracked::Alloc=tracked::Alloc;
#[cfg(not(feature="count-alloc"))]
fn cpu_ns()->u128{let mut ts=libc::timespec{tv_sec:0,tv_nsec:0};assert_eq!(unsafe{libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID,&mut ts)},0);(ts.tv_sec as u128)*1_000_000_000+ts.tv_nsec as u128}
fn bench(a:impl Fn(),b:impl Fn(),c:impl Fn())->Value{
    #[cfg(feature="count-alloc")]
    {
        let stat=|z:[usize;3]|json!({"peak_live_requested_bytes":z[0],"alloc_or_realloc_calls":z[1],"summed_requested_bytes":z[2]});
        json!({"baseline":stat(tracked::measure(a)),"direct":stat(tracked::measure(b)),"buffered":stat(tracked::measure(c))})
    }
    #[cfg(not(feature="count-alloc"))]
    {
        let fs:[&dyn Fn();3]=[&a,&b,&c];
        for _ in 0..4{for f in fs{f()}}
        let mut cpu:[Vec<f64>;3]=std::array::from_fn(|_|Vec::new());let mut wall=cpu.clone();
        let order=[[0,1,2],[1,2,0],[2,0,1],[2,1,0],[1,0,2],[0,2,1]];
        const REPS:usize=4;
        for r in 0..60{
            for i in order[r%6]{
                let t=std::time::Instant::now();let c=cpu_ns();for _ in 0..REPS{fs[i]()}
                cpu[i].push((cpu_ns()-c)as f64/1000./REPS as f64);
                wall[i].push(t.elapsed().as_nanos()as f64/1000./REPS as f64);
            }
        }
        let stat=|mut a:Vec<f64>|{a.sort_by(f64::total_cmp);json!({"samples":a.len(),"p50_us":a[a.len()/2],"p95_us":a[(a.len()*95).div_ceil(100)-1],"mean_us":a.iter().sum::<f64>()/a.len()as f64})};
        let [a,b,c]=cpu;let [wa,wb,wc]=wall;
        json!({"baseline_cpu":stat(a),"direct_cpu":stat(b),"buffered_cpu":stat(c),"baseline_wall":stat(wa),"direct_wall":stat(wb),"buffered_wall":stat(wc),"alloc_counting_disabled":true,"reps":REPS})
    }
}
fn digest_compare(value:&impl serde::Serialize){
    let a=baseline::identify(value).unwrap();assert_eq!(a,direct::identify(value).unwrap());
    assert_eq!(a,candidate::identify(value).unwrap());
}
fn main(){
    let a=baseline::Harness::new(true,0);let b=direct::Harness::new(true,0);let c=candidate::Harness::new(true,0);
    let all=a.all();assert_eq!(all,b.all());assert_eq!(all,c.all());assert_eq!(a.report_json(),b.report_json());assert_eq!(a.report_json(),c.report_json());
    let h=bench(||a.hash_all(),||b.hash_all(),||c.hash_all());
    let e=bench(||a.evaluate_with_digest(),||b.evaluate_with_digest(),||c.evaluate_with_digest());
    let value=json!({"unicode":"a\"\n語".repeat(31200),"nested":[1,2,null,true,"x"]});digest_compare(&value);
    let bytes=serde_json::to_vec(&value).unwrap().len();
    let large=bench(||{black_box(baseline::identify(&value).unwrap());},||{black_box(direct::identify(&value).unwrap());},||{black_box(candidate::identify(&value).unwrap());});
    println!("{}",serde_json::to_string_pretty(&json!({"final_identity_values":all.len(),"final_receipts":240,
        "same_digests_and_report":true,"final_hash_workload":h,"final_evaluate_with_receipt_witness_digest":e,
        "large_serializable_value_bytes":bytes,"large_serialize_hash":large,
        "scope":"generated evaluation fixtures; production scoring and receipt witness digest, no SQL/network/actual predictions"})).unwrap());
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_reports_and_digests_adverse_cases(){
        for stage in [false,true]{
            for variant in 0..4{
                let a=baseline::Harness::new(stage,variant);let b=direct::Harness::new(stage,variant);let c=candidate::Harness::new(stage,variant);
                assert_eq!(a.all(),b.all());assert_eq!(a.all(),c.all());assert_eq!(a.report_json(),b.report_json());assert_eq!(a.report_json(),c.report_json());
            }
        }
    }
    #[test]
    fn arbitrary_json_unicode_boundaries(){
        for n in [0,1,2,31,32,63,64,65,127,128,255,256,1023,1024,1025,2047,2048,2049,4096,65536,300000]{
            digest_compare(&"a".repeat(n));digest_compare(&json!({"s":"\n\t\\\"語".repeat(n.min(30000)), "b":[null,true,false,42,1.25]}));
        }
    }
    #[test]
    fn serializer_error_refused_no_partial_digest(){
        struct Bad;
        impl serde::Serialize for Bad{
            fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error>{
                use serde::ser::{SerializeSeq,Error};
                let mut seq=s.serialize_seq(Some(2))?;seq.serialize_element(&"first".repeat(2000))?;
                Err(S::Error::custom("synthetic serialization failure"))
            }
        }
        assert!(baseline::identify(&Bad).is_err());assert!(direct::identify(&Bad).is_err());assert!(candidate::identify(&Bad).is_err());
    }
}
