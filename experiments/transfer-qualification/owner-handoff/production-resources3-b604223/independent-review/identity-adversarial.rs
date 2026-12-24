use serde::{Serialize, Serializer};use sha2::{Sha256,Digest};use serde_json::{json,Value};type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
fn identity_before(value: &impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(value)?)))
}
fn identity_final(value: &impl Serialize) -> Result<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, value)?;
    Ok(format!("{:x}", hash.finalize()))
}
fn check(x:&impl Serialize,n:&mut [u64;3]){let a=identity_before(x).map_err(|e|e.to_string());let b=identity_final(x).map_err(|e|e.to_string());assert_eq!(a,b);n[0]+=1;if a.is_ok(){n[1]+=1}else{n[2]+=1}}
#[derive(Serialize)] struct Mixed<'a>{name:&'a str, size:u128, signed:i128,values:Vec<f64>,extra:Value}
#[derive(Serialize)] enum Thing{Unit, New(u64), Tup(u8,String), Struct {a:bool,b:Vec<u8>}}
struct B(Vec<u8>);impl Serialize for B{fn serialize<S:Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{s.serialize_bytes(&self.0)}}
struct Fmt(String);impl Serialize for Fmt {fn serialize<S:Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{s.collect_str(&self.0)}}
struct Broken(usize);impl Serialize for Broken{fn serialize<S:Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{use serde::ser::{SerializeMap,Error};let mut m=s.serialize_map(None)?; m.serialize_entry("first",&"a\n🫧".repeat(self.0))?;Err(S::Error::custom("synthetic partial failure"))}}
struct BadKey(usize);impl Serialize for BadKey{fn serialize<S:Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{use serde::ser::SerializeMap;let mut m=s.serialize_map(Some(2))?; m.serialize_entry("first",&"x".repeat(self.0))?;m.serialize_entry(&Some(vec![0,255]),"bad")?;m.end()}}
fn random(s:&mut u64)->u64{*s^=*s<<13;*s^=*s>>7;*s^=*s<<17;*s}
fn main(){let mut n=[0;3];let mut s=0x9fe0_a241_abcd_8611;for k in 0..2048{let chars=['\u{0000}','\u{0001}','\u{001f}','\u{007f}','\n','\r','\t','\u{0080}','"','\\','🫧','é','\u{2028}','\u{2029}','一','a','A','9'];let mut text=String::new();for _ in 0..(k%127){text.push(chars[(random(&mut s)%chars.len() as u64)as usize])}let value=Mixed{name:&text,size:u128::MAX-k as u128,signed:i128::MIN+k as i128,values:vec![f64::from_bits(random(&mut s)),f64::NAN,f64::INFINITY,f64::NEG_INFINITY,-0.0,0.0,f64::MIN_POSITIVE],extra:json!({"nested":[null,true,false,{"key":&text}],"float":123.45})};check(&value,&mut n);check(&Thing::Tup((k%256)as u8,text.clone()),&mut n);check(&Fmt(text),&mut n);check(&B((0..k%1025).map(|p|p as u8).collect()),&mut n);}
for k in [0,1,7,31,32,63,64,65,127,128,255,256,1023,1024,1025,4095,4096,65536] {let p="\u{0000}\\\n💫A".repeat(k);check(&p,&mut n);check(&Broken(k),&mut n);check(&BadKey(k),&mut n);check(&Thing::Struct{a:true,b:vec![255;k]},&mut n);}
check(&Thing::Unit,&mut n);check(&Thing::New(u64::MAX),&mut n);println!("total={} exact_success={} exact_error={}",n[0],n[1],n[2]);}
