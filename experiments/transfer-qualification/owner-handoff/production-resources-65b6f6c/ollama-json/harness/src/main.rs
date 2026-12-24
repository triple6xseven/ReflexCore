#![allow(dead_code)]
mod baseline;
mod candidate;
use serde_json::{json,Value};
use std::hint::black_box;

const MODEL:&str="owned-model:latest";
const DIGEST:&str="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
fn entry(name:&str)->Value{
    json!({"name":name,"model":name,"modified_at":"2026-01-01T10:00:00Z","size":1860000000,
      "digest":DIGEST,"details":{"parent_model":"","format":"gguf","family":"qwen",
      "families":["qwen","text"],"parameter_size":"2.0B","quantization_level":"Q4_K_M"},
      "capabilities":["completion"],"provider_diagnostic":{"not_used":[1,2,3], "labels":["a","b","c"]}})
}
fn catalog(n:usize,padding:usize)->String{
    let mut rows:Vec<_>=(0..n-1).map(|i|entry(&format!("other-{i}:latest"))).collect();
    rows.push(entry(MODEL));let mut v=json!({"models":rows,"unrelated":{"padding":"x".repeat(padding)}});
    if padding>0{
        for x in v["models"].as_array_mut().unwrap(){
            x["details"]["more_metadata"]=json!({"ranges":[1,2,3,4],"note":"test","values":["alpha","beta","gamma"]});
        }
    }
    let raw=v.to_string();assert!(raw.len()<=32768);raw
}
fn request(padding:usize)->String{
    let raw=json!({"model":MODEL,"prompt":"x".repeat(padding),"format":{"type":"object","properties":{"answer":{"type":"string"}}},
        "stream":false,"options":{"temperature":0.0,"num_predict":64,"stop":["a","b","c"]},"keep_alive":0}).to_string();
    assert!(raw.len()<=4096);raw
}
fn same(raw:&str,model:&str){
    assert_eq!(baseline::identity_pair(raw,model),candidate::identity_pair(raw,model),"catalog case");
    assert_eq!(baseline::request_model(raw),candidate::request_model(raw),"request case");
}
#[cfg(feature="count-alloc")]
mod tracked {
    use std::{alloc::{GlobalAlloc,Layout,System},sync::atomic::{AtomicU64,AtomicBool,Ordering::Relaxed}};
    static ON:AtomicBool=AtomicBool::new(false);static COUNT:AtomicU64=AtomicU64::new(0);static BYTES:AtomicU64=AtomicU64::new(0);
    pub struct Alloc;
    fn count(n:usize){if ON.load(Relaxed){COUNT.fetch_add(1,Relaxed);BYTES.fetch_add(n as u64,Relaxed);}}
    unsafe impl GlobalAlloc for Alloc {
        unsafe fn alloc(&self,l:Layout)->*mut u8{count(l.size());unsafe{System.alloc(l)}}
        unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8{count(l.size());unsafe{System.alloc_zeroed(l)}}
        unsafe fn dealloc(&self,p:*mut u8,l:Layout){unsafe{System.dealloc(p,l)}}
        unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{count(n);unsafe{System.realloc(p,l,n)}}
    }
    pub fn measure(f:impl FnOnce())->[u64;2]{COUNT.store(0,Relaxed);BYTES.store(0,Relaxed);ON.store(true,Relaxed);f();ON.store(false,Relaxed);[COUNT.load(Relaxed),BYTES.load(Relaxed)]}
}
#[cfg(feature="count-alloc")]
#[global_allocator]
static ALLOC:tracked::Alloc=tracked::Alloc;
fn bench(raw:&str,kind:&str)->Value{
    same(raw,MODEL);
    let old=||if kind=="catalog"{black_box(baseline::identity_pair(black_box(raw),MODEL));}else{black_box(baseline::request_eq(black_box(raw),MODEL));};
    let new=||if kind=="catalog"{black_box(candidate::identity_pair(black_box(raw),MODEL));}else{black_box(candidate::request_eq(black_box(raw),MODEL));};
    let mut out=json!({"bytes":raw.len(),"kind":kind,"same_result":true});
    #[cfg(feature="count-alloc")]
    {
        let a=tracked::measure(||old());let b=tracked::measure(||new());
        out["allocation"]=json!({"calls_before":a[0],"calls_after":b[0],"requested_bytes_before":a[1],"requested_bytes_after":b[1]});
    }
    #[cfg(not(feature="count-alloc"))]
    {
        for _ in 0..50{old();new();}
        let mut a=Vec::new();let mut b=Vec::new();
        const N:usize=200;const REPS:usize=16;
        for i in 0..N{
            let measure=|f:&dyn Fn()|{let t=std::time::Instant::now();for _ in 0..REPS{f()}t.elapsed().as_nanos()as f64/REPS as f64};
            let (x,y)=if i%2==0{(measure(&old),measure(&new))}else{let y=measure(&new);(measure(&old),y)};
            a.push(x);b.push(y);
        }
        let stat=|mut a:Vec<f64>|{a.sort_by(f64::total_cmp);json!({"samples":a.len(),"p50_ns":a[a.len()/2],"p95_ns":a[(a.len()*95).div_ceil(100)-1],"mean_ns":a.iter().sum::<f64>()/a.len()as f64})};
        out["latency"]=json!({"before":stat(a),"after":stat(b),"alloc_counting_disabled":true,"reps":REPS});
    }
    out
}
fn main(){
    let result=json!({"one_model":bench(&catalog(1,0),"catalog"),"eight_models":bench(&catalog(8,0),"catalog"),
        "large_catalog":bench(&catalog(40,1000),"catalog"),"small_request":bench(&request(100),"request"),
        "large_request":bench(&request(3600),"request")});
    println!("{}",serde_json::to_string_pretty(&result).unwrap());
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_catalog_gate_variants(){
        for n in [1,8,40]{same(&catalog(n,10),MODEL);}
        let mut v=entry(MODEL);
        for (key,value) in [("remote_host",json!(false)),("remote_model",json!({})),("digest",json!("BAD")),("capabilities",json!(["embedding"])),("capabilities",json!([{},1,"completion"])),("capabilities",json!(null)),("details",json!({"format":"gguf","quantization_level":"INVALID?"})),("details",json!({"format":"bad"})),("details",json!([])),("name",json!(17))]{
            let mut x=v.clone();x[key]=value;same(&json!({"models":[x]}).to_string(),MODEL);
        }
        v["details"]["quantization_level"]=json!("q_7");same(&json!({"models":[v.clone(),v]}).to_string(),MODEL);
        for raw in ["null","[]","1","false","\"x\"","{\"models\":null}","{\"models\":{}}","{\"models\":[1,false,[],null,{}]}","{\"model\":null}"]{same(raw,MODEL);}
    }
    #[test]
    fn escaped_and_duplicate_fields_last_wins(){
        let base=entry(MODEL).to_string();
        for r in [
            format!(r#"{{"models":[{}],"models":[null]}}"#,base),
            format!(r#"{{"models":[null],"mo\u0064els":[{}]}}"#,base),
            format!(r#"{{"models":[{{"name":"bad",{} }}]}}"#,&base[1..base.len()-1]),
            format!(r#"{{"models":[{{{},"dige\u0073t":"bad"}}]}}"#,&base[1..base.len()-1]),
            format!(r#"{{"models":[{{{},"details":{{"format":"bad","format":"gguf","quantization_level":"Q4_K_M"}}}}]}}"#,&base[1..base.len()-1]),
            format!(r#"{{"models":[{{{},"remote_host":"x","remote_host":null,"capabilities":[0,"completion"]}}]}}"#,&base[1..base.len()-1]),
            r#"{"model":"bad","mo\u0064el":"owned-model:latest","unknown":{"a":1,"a":2}}"#.into(),
            r#"{"model":"owned-model:lat\u0065st","model":"bad"}"#.into(),
        ]{same(&r,MODEL);}
    }
    #[test]
    fn discarded_fields_still_reject_invalid_json(){
        for bad in ["1e309","-1e9999",r#""\uD800""#,r#""\uZZZZ""#,"[1,]","{\"a\":}","01","true false","1."]{
            let r=format!(r#"{{"model":"{MODEL}","unknown":{bad}}}"#);same(&r,MODEL);
            assert!(!baseline::request_model(&r).0);
            let r=format!(r#"{{"models":[{}],"unknown":{bad}}}"#,entry(MODEL));same(&r,MODEL);
            assert!(baseline::identity_pair(&r,MODEL).is_none());
        }
        for depth in 120..135{
            let nested=format!("{}0{}","[".repeat(depth),"]".repeat(depth));let r=format!(r#"{{"model":"{MODEL}","other":{nested}}}"#);same(&r,MODEL);
        }
        for raw in ["","{}x","{\"model\":\"a\"} {}","{","[{}"]{same(raw,MODEL);}
    }
    fn next(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
    fn val(s:&mut u64,d:u8)->Value{
        match next(s)%8{
            0=>json!(null),1=>json!(true),2=>json!(next(s)),3=>json!(MODEL),4=>json!(DIGEST),
            5=>json!("gguf"),6 if d>0=>json!([val(s,d-1),val(s,d-1)]),
            7 if d>0=>json!({"unrelated":val(s,d-1),"nested":val(s,d-1)}),_=>json!("α"),
        }
    }
    #[test]
    fn generated_projection_differential(){
        let mut s=37;
        for i in 0..4096{
            let mut e=entry(MODEL);
            let key=["name","digest","details","remote_host","remote_model","capabilities","extra"][i%7];
            e[key]=val(&mut s,3);
            let raw=json!({"models":[e,val(&mut s,2)],"model":val(&mut s,2),"unknown":val(&mut s,3)}).to_string();same(&raw,MODEL);
        }
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    use std::{io::{Read,Write},net::{TcpListener,TcpStream},sync::{Arc,atomic::{AtomicBool,Ordering}},thread,time::{Duration,Instant}};
    #[derive(Debug,PartialEq,Eq)]
    struct Summary{status:&'static str,sent:bool,metadata:Option<(String,Option<String>)>,reply:Option<String>,response_bytes:usize,submission:String}
    fn accept(listener:&TcpListener,end:Instant)->Option<TcpStream>{
        loop{
            match listener.accept(){
                Ok((s,_))=>return Some(s),
                Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>{
                    if Instant::now()>=end{return None}
                    thread::sleep(Duration::from_millis(1));
                }
                Err(e)=>panic!("accept {e}")
            }
        }
    }
    fn receive(s:&mut TcpStream)->(String,Vec<u8>){
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut h=Vec::new();let mut b=[0u8;1];
        while !h.ends_with(b"\r\n\r\n"){
            s.read_exact(&mut b).unwrap();h.push(b[0]);assert!(h.len()<8192);
        }
        let text=String::from_utf8(h).unwrap();
        let length=text.lines().filter_map(|l|l.split_once(':'))
            .find(|(k,_)|k.eq_ignore_ascii_case("content-length")).map(|(_,v)|v.trim().parse::<usize>().unwrap()).unwrap_or(0);
        assert!(length<=4096);
        let mut payload=vec![0;length];s.read_exact(&mut payload).unwrap();
        (text.lines().next().unwrap().into(),payload)
    }
    fn response(s:&mut TcpStream,body:&str){
        write!(s,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();s.flush().unwrap();
    }
    fn serve(tags:String,reply:String,allow_post:bool,stop_after_tags:Arc<AtomicBool>,cancel:bool)->(u16,thread::JoinHandle<Vec<(String,Vec<u8>)>>){
        let listener=TcpListener::bind("127.0.0.1:0").unwrap();listener.set_nonblocking(true).unwrap();let port=listener.local_addr().unwrap().port();
        let worker=thread::spawn(move||{
            let end=Instant::now()+Duration::from_secs(3);
            let mut first=accept(&listener,end).expect("GET");
            let mut events=vec![receive(&mut first)];assert_eq!(events[0].0,"GET /api/tags HTTP/1.1");
            if cancel{stop_after_tags.store(true,Ordering::SeqCst);}
            response(&mut first,&tags);drop(first);
            if let Some(mut s)=accept(&listener,if allow_post{end}else{Instant::now()+Duration::from_millis(100)}){
                events.push(receive(&mut s));response(&mut s,&reply);
            }
            events
        });
        (port,worker)
    }
    macro_rules! invoke {
        ($m:ident,$body:expr,$port:expr,$flag:expr)=>{
            {
                use $m::{Submission,WireStatus,Interrupted};
                let mut state=Submission::NotAttempted;
                let v=$m::generate($body,$port,Instant::now()+Duration::from_secs(2),|_|$flag.load(Ordering::SeqCst),&mut state);
                match v {
                    Ok(w)=>Summary{status:match w.status{WireStatus::Ok=>"ok",WireStatus::Unavailable=>"unavailable",WireStatus::Oversize=>"oversize",WireStatus::Timeout=>"timeout",WireStatus::ModelNotLocal=>"not_local"},
                        sent:w.sent,metadata:w.metadata.map(|m|(m.digest,m.quantization)),reply:w.reply,response_bytes:w.response_bytes,submission:format!("{state:?}")},
                    Err(e)=>Summary{status:match e{Interrupted::Timeout=>"interrupted_timeout",Interrupted::Cancelled=>"cancelled"},sent:false,metadata:None,reply:None,response_bytes:0,submission:format!("{state:?}")},
                }
            }
        }
    }
    fn run(tags:String,reply:String,post:bool,cancel:bool)->(Summary,Vec<(String,Vec<u8>)>){
        let body=request(3000);
        let a=Arc::new(AtomicBool::new(false));let (port,h)=serve(tags.clone(),reply.clone(),post,a.clone(),cancel);
        let x=invoke!(baseline,&body,port,a);let tx=h.join().unwrap();
        let b=Arc::new(AtomicBool::new(false));let (port,h)=serve(tags,reply,post,b.clone(),cancel);
        let y=invoke!(candidate,&body,port,b);let ty=h.join().unwrap();
        assert_eq!(x,y);assert_eq!(tx,ty);assert_eq!(tx.len(),1+post as usize);
        if post{assert_eq!(tx[1].0,"POST /api/generate HTTP/1.1");assert_eq!(tx[1].1,body.as_bytes());}
        (x,tx)
    }
    #[test]
    fn one_post_exact_body_and_terminal_witness(){
        let reply=json!({"model":MODEL,"done":true,"response":"fixture"}).to_string();
        let (s,_)=run(catalog(8,50),reply,true,false);
        assert_eq!(s.status,"ok");assert_eq!(s.submission,"CompletionReported");assert!(s.sent);
    }
    #[test]
    fn invalid_remote_and_bad_unknown_catalog_no_post(){
        let mut e=entry(MODEL);e["remote_host"]=json!("remote");
        let (s,_)=run(json!({"models":[e]}).to_string(),"{}".into(),false,false);
        assert_eq!(s.status,"not_local");assert_eq!(s.submission,"NotAttempted");
        let tags=format!(r#"{{"models":[{}],"unknown":1e9999}}"#,entry(MODEL));
        let (s,_)=run(tags,"{}".into(),false,false);assert_eq!(s.status,"not_local");
    }
    #[test]
    fn cancelled_after_tags_before_first_post(){
        let (s,_)=run(catalog(8,50),"{}".into(),false,true);
        assert_eq!(s.status,"cancelled");assert_eq!(s.submission,"NotAttempted");
    }
    #[test]
    fn oversized_response_and_wrong_terminal_unchanged(){
        let (s,_)=run(catalog(8,50),"x".repeat(8193),true,false);
        assert_eq!(s.status,"oversize");assert_eq!(s.submission,"EndpointResponded");
        let reply=json!({"model":"other","done":true,"response":"fixture"}).to_string();
        let (s,_)=run(catalog(8,50),reply,true,false);
        assert_eq!(s.status,"ok");assert_eq!(s.submission,"EndpointResponded");
    }
}
