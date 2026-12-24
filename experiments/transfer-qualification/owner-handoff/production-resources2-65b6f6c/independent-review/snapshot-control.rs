mod digest;
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
fn old(p:&Value)->String{let mut b=p.clone();b.as_object_mut().unwrap().remove("native_hook_arrivals");format!("{:x}",Sha256::digest(b.to_string().as_bytes()))}
fn rand(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn value(s:&mut u64,depth:usize)->Value{
    let n=rand(s);match n%10{
        0=>Value::Null,1=>json!(n%2==0),2=>json!(n),3=>json!(n as i64),4=>json!(f64::from_bits(n & 0x7FEF_FFFF_FFFF_FFFF)),
        5=>json!(-0.0),6=>json!(format!("Unicode: \u{2028}雪\0\n\"\\/😀{n}")),7=>json!("native_hook_arrivals"),
        8 if depth>0=>Value::Array((0..n%8).map(|_|value(s,depth-1)).collect()),
        _ if depth>0=>{let mut m=serde_json::Map::new();for i in 0..n%8{let k=if i==0{"native_hook_arrivals".into()}else{format!("\u{2029}\"a{i}")};m.insert(k,value(s,depth-1));}Value::Object(m)},
        _=>json!(n%256)
    }
}
fn main(){
    let mut s=0x65b6_f6cc_1234_5678;
    let mut checks=0;
    for n in 0..1024{
        let mut p=serde_json::Map::new();let c=rand(&mut s)%25;
        for i in (0..c).rev(){let k=if n%4==0&&i==c/2{"native_hook_arrivals".into()}else{format!("key{n}_{i}\u{2028}\n")};p.insert(k,value(&mut s,4));}
        let mut p=Value::Object(p);let before=p.clone();let sha=digest::snapshot_digest(&p).unwrap();assert_eq!(sha,old(&p));assert_eq!(p,before);checks+=1;
        p["native_hook_arrivals"]=value(&mut s,5);assert_eq!(digest::snapshot_digest(&p).unwrap(),sha);assert_eq!(digest::snapshot_digest(&p).unwrap(),old(&p));checks+=1;
        // A nested same-named key must remain significant; only top-level excluded.
        p["new"] = json!({"native_hook_arrivals":n});assert_ne!(digest::snapshot_digest(&p).unwrap(),sha);assert_eq!(digest::snapshot_digest(&p).unwrap(),old(&p));checks+=1;
        p["new"]["native_hook_arrivals"]=json!(n+1);assert_eq!(digest::snapshot_digest(&p).unwrap(),old(&p));checks+=1;
    }
    for p in [Value::Null,json!(0),json!(""),json!([])]{assert!(digest::snapshot_digest(&p).is_err());}
    println!("{checks} exact generated packet/digest comparisons, no mutation, 4 nonobject refusals.");
}
