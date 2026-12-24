mod before;mod after;
fn compare(s:&str,which:u8){
    if which==0{assert_eq!(before::identify(s,"fixture"),after::identify(s,"fixture"),"catalog {s}")}
    else{assert_eq!(before::request_model(s),after::request_model(s),"request {s}")}
}
fn main(){
 let d="a".repeat(64);let start=format!(r#"{{"name":"fixture","digest":"{d}","details":{{"format":"gguf","quantization_level":"Q4_K_M"}}"#);
 let base=format!(r#"{{"models":[{start}}}]}}"#);
 assert!(before::identify(&base,"fixture").is_some());assert!(after::identify(&base,"fixture").is_some());
 let vals=["null","true","false","0","18446744073709551616","1e309","-1e309","-0.0","0.1","\"bad\\uD800\"","\"\u{1} control\"","\"\\u0061\"","[]","{}","[[],{},true]","{\"a\":1,\"a\":2}","1e-9999","[1,]","\"unterminated","\"completion\""];
 let mut cases=0;
 for v in vals{
  for k in ["remote_host","remote_model","capabilities","name","digest","details","extra","quantization_level","format"]{
    let s=format!(r#"{{"models":[{start},"{k}":{v}}}]}}"#);compare(&s,0);cases+=1;
    let s=format!(r#"{{"models":[{start},"extra":{{"nested":{v}}}}}]}}"#);compare(&s,0);cases+=1;
  }
  for k in ["model","unused","extra","details"]{
    let s=format!(r#"{{"model":"fixture","{k}":{v}}}"#);compare(&s,1);cases+=1;
  }
 }
 for depth in [0,1,16,63,120,125,126,127,128,129,130,200]{
  let nested=format!("{}0{}","[".repeat(depth),"]".repeat(depth));let s=format!(r#"{{"models":[{start},"unused":{nested}}}]}}"#);compare(&s,0);cases+=1;
  let s=format!(r#"{{"model":"fixture","unused":{nested}}}"#);compare(&s,1);cases+=1;
 }
 for s in [format!(r#"{{"models":[{start}}},{start}}}]}}"#),format!(r#"{{"models":[{start}}}],"models":[]}}"#),format!(r#"{{"models":false,"models":[{start}}}]}}"#),format!(r#"{{"models":[{start}}},1,null,[],{{}}]}}"#)]{compare(&s,0);cases+=1;}
 // Generated escaped key duplicates must overwrite, not be ignored or double counted.
 for s in [format!(r#"{{"m\u006fdels":[{start}}}]}}"#),format!(r#"{{"models":[{start},"d\u0069gest":null}}]}}"#),r#"{"model":"fixture","m\u006fdel":null}"#.to_string()]{
   compare(&s,0);compare(&s,1);cases+=2;
 }
 println!("{} matched parse/admission controls incl duplicate keys, escaped keys, discarded malformed float/UTF, depth and retained wrong types",cases);
}
