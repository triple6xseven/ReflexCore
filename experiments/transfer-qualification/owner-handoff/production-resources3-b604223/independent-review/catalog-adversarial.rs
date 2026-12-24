use serde::Deserialize;use serde_json::{json,Value}; type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Directory {
    schema: u8,
    routes: Vec<Route>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    component: String,
    topic: String,
    shard: String,
    keys: Vec<String>,
    #[serde(default)]
    record_ids: Vec<String>,
}

// Schema 2 is the normal committed directory. A successful strict typed
// parse needs no intermediate Value tree. Preserve the old discriminator and
// diagnostic order for legacy, malformed, duplicate or unsupported schemas.
fn parse_directory(bytes: &[u8]) -> Result<Option<Directory>> {
    let typed = serde_json::from_slice::<Directory>(bytes);
    if !matches!(&typed, Ok(directory) if directory.schema == 2) {
        let header: Value = serde_json::from_slice(bytes)?;
        if header["schema"] == 1 {
            return Ok(None);
        }
    }
    let directory = typed?;
    if directory.schema != 2 || directory.routes.len() > 512 {
        return Err("Invalid catalogue directory".into());
    }
    Ok(Some(directory))
}

fn original(bytes:&[u8])->Result<Option<Directory>> {let header:Value=serde_json::from_slice(bytes)?;if header["schema"]==1{return Ok(None)};let directory:Directory=serde_json::from_slice(bytes)?;if directory.schema!=2||directory.routes.len()>512{return Err("Invalid catalogue directory".into())};Ok(Some(directory))}
fn res(value:Result<Option<Directory>>)->std::result::Result<Value,String>{value.map(|d|d.map(|d|json!({"schema":d.schema,"routes":d.routes.into_iter().map(|r|json!([r.component,r.topic,r.shard,r.keys,r.record_ids])).collect::<Vec<_>>()})).unwrap_or(Value::Null)).map_err(|e|e.to_string())}
fn check(s:&[u8], n:&mut [usize;4]) {let a=res(original(s));let b=res(parse_directory(s));assert_eq!(a,b,"{}",String::from_utf8_lossy(s));n[0]+=1;match a{Err(_)=>n[1]+=1,Ok(Value::Null)=>n[2]+=1,Ok(_)=>n[3]+=1}}
fn main(){let mut n=[0;4];let route=r#"{"component":"universal","topic":"fixture","shard":"fixture","keys":["test","escaped\u0000","\ud83d\udca9"],"record_ids":["x"]}"#;let seq=r#"["universal","fixture","fixture",["test","escaped\u0000","\ud83d\udca9"],["x"]]"#;
// Test every schema lexeme, all duplicate-order pairs (escaped key), route as tuple and map.
let lex=["0","1","2","3","255","256","-1","-0","1.0","2.0","1e0","2e0","2e+0","18446744073709551616","1e309","true","false","null","\"2\"","[]","{}"];
for a in lex {for b in lex {for r in [route,seq] {for prefix in ["schema",r"\u0073chema"] {let s=format!(r#"{{"schema":{a},"{prefix}":{b},"routes":[{r}]}}"#);check(s.as_bytes(),&mut n)}}}}
for v in lex{for r in [route,seq] {for s in [format!(r#"{{"schema":{v},"routes":[{r}]}}"#), format!(r#"[{v},[{r}]]"#), format!(r#"{{"routes":[{r}],"schema":{v}}}"#)] {check(s.as_bytes(),&mut n);}}}
// Alternate every routable string with invalid field types, invalid UTF8 and surrogate pairs.
for field in ["component","topic","shard","keys","record_ids"] {for raw in ["null","false","42","1e309","{}","[]",r#"["\ud800"]"#,r#""\ud800""#,r#""\ud800\ud800""#,r#""\ud800\udc00""#,r#""\udc00""#,r#"["\u0000"]"#,r#""\u0000""#,r#"["foo",null]"#] {let p=format!(r#"{{"schema":2,"routes":[{{"{field}":{raw},"component":"c","topic":"t","shard":"s","keys":[],"record_ids":[]}}]}}"#);check(p.as_bytes(),&mut n);let mut val:Value=serde_json::from_str(route).unwrap();if let Ok(v)=serde_json::from_str(raw){val[field]=v;check(&serde_json::to_vec(&json!({"schema":2,"routes":[val]})).unwrap(),&mut n)}}}
for depth in 1..160{let inner=format!("{}null{}","[".repeat(depth),"]".repeat(depth));for schema in [1,2,3] {for key in ["routes","records","unknown"]{let x=format!(r#"{{"schema":{schema},"{key}":{inner}}}"#);check(x.as_bytes(),&mut n)}}}
for size in [0,1,24,95,96,511,512,513,1000]{for r in [route,seq] {for schema in [1,2,3]{let x=format!(r#"{{"routes":[{}],"schema":{schema}}}"#,vec![r;size].join(","));check(x.as_bytes(),&mut n)}}}
let x=format!(r#"{{"schema":2,"routes":[{route}]}}"#).into_bytes();for i in 0..x.len(){for b in [0,0x1f,0x22,0x5c,0x7f,0x80,0xc0,0xc2,0xdf,0xe0,0xed,0xef,0xf0,0xf4,0xff]{let mut y=x.clone();y[i]=b;check(&y,&mut n)}}
for i in 0..x.len(){let mut y=x.clone();y.splice(i..i,[0xef,0xbb,0xbf]);check(&y,&mut n)}
for payload in [r#"{"schema":2,"routes":[]}"#,r#"[2,[]]"#,r#"{"schema":1,"records":[]}"#,r#"{"schema":2,"routes":[],"schema":1}"#]{for tail in [b"".as_slice(),b"\n",b"\r\n",b"\0",b"\xFF",b" {}",b" 1",b"[]",b"true"]{let mut b=payload.as_bytes().to_vec();b.extend_from_slice(tail);check(&b,&mut n);let mut b=tail.to_vec();b.extend_from_slice(payload.as_bytes());check(&b,&mut n)}}
println!("total={} rejected={} legacy={} schema2={}",n[0],n[1],n[2],n[3]);}
