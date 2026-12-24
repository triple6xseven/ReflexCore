#![allow(non_snake_case,dead_code)]
use serde_json::{json,Value};
use std::{alloc::{GlobalAlloc, Layout,System},sync::atomic::{AtomicUsize,Ordering::Relaxed},time::Instant,
 cell::Cell,fmt::{self,Write},ops::Deref,rc::Rc};
type Result<T>=std::result::Result<T,Box<dyn std::error::Error>>;
struct Count;
static CALLS:AtomicUsize=AtomicUsize::new(0);
static BYTES:AtomicUsize=AtomicUsize::new(0);
static LIVE:AtomicUsize=AtomicUsize::new(0);
static PEAK:AtomicUsize=AtomicUsize::new(0);
fn increase(n:usize){let l=LIVE.fetch_add(n,Relaxed)+n;PEAK.fetch_max(l,Relaxed);}
unsafe impl GlobalAlloc for Count{
 unsafe fn alloc(&self,l:Layout)->*mut u8 {let p=System.alloc(l);if !p.is_null(){CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(l.size(),Relaxed);increase(l.size());}p}
 unsafe fn dealloc(&self,p:*mut u8,l:Layout){LIVE.fetch_sub(l.size(),Relaxed);System.dealloc(p,l)}
 unsafe fn realloc(&self,p:*mut u8,l:Layout,n:usize)->*mut u8{let q=System.realloc(p,l,n);if !q.is_null(){CALLS.fetch_add(1,Relaxed);BYTES.fetch_add(n,Relaxed);if n>l.size(){increase(n-l.size())}else{LIVE.fetch_sub(l.size()-n,Relaxed);}}q}
}
#[global_allocator]static ALLOC:Count=Count;
struct Wide<'a>(&'a [u16]);
impl Deref for Wide<'_>{type Target=[u16];fn deref(&self)->&[u16]{self.0}}
impl fmt::Display for Wide<'_>{
 fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{
  for c in char::decode_utf16(self.0.iter().copied()){f.write_char(c.unwrap_or(char::REPLACEMENT_CHARACTER))?;}Ok(())
 }
}
type ProviderResult<T>=std::result::Result<T,()>;
struct Bool(bool);
impl Bool{fn as_bool(&self)->bool{self.0}}
struct Control(i32);
struct Rect{left:i32,top:i32,right:i32,bottom:i32}
struct Provider{fields:[Vec<u16>;5],password:bool,fail:u16,trace:Cell<u64>}
#[derive(Clone)]struct IUIAutomationElement(Rc<Provider>);
impl IUIAutomationElement{
 fn new(fields:[Vec<u16>;5],password:bool,fail:u16)->Self{Self(Rc::new(Provider{fields,password,fail,trace:Cell::new(0)}))}
 fn value<T>(&self,id:u8,value:T)->ProviderResult<T>{
  self.0.trace.set(self.0.trace.get().wrapping_mul(16)+id as u64);
  if self.0.fail&(1<<(id-1))!=0{Err(())}else{Ok(value)}
 }
 unsafe fn CurrentIsPassword(&self)->ProviderResult<Bool>{self.value(1,Bool(self.0.password))}
 unsafe fn CurrentName(&self)->ProviderResult<Wide<'_>>{self.value(2,Wide(&self.0.fields[0]))}
 unsafe fn CurrentControlType(&self)->ProviderResult<Control>{self.value(3,Control(50000))}
 unsafe fn CurrentBoundingRectangle(&self)->ProviderResult<Rect>{self.value(4,Rect{left:-7,top:4,right:123,bottom:9})}
 unsafe fn CurrentProcessId(&self)->ProviderResult<i32>{self.value(5,42)}
 unsafe fn CurrentLocalizedControlType(&self)->ProviderResult<Wide<'_>>{self.value(6,Wide(&self.0.fields[1]))}
 unsafe fn CurrentAutomationId(&self)->ProviderResult<Wide<'_>>{self.value(7,Wide(&self.0.fields[2]))}
 unsafe fn CurrentClassName(&self)->ProviderResult<Wide<'_>>{self.value(8,Wide(&self.0.fields[3]))}
 unsafe fn CurrentFrameworkId(&self)->ProviderResult<Wide<'_>>{self.value(9,Wide(&self.0.fields[4]))}
 unsafe fn CurrentIsEnabled(&self)->ProviderResult<Bool>{self.value(10,Bool(true))}
 unsafe fn CurrentIsOffscreen(&self)->ProviderResult<Bool>{self.value(11,Bool(false))}
 unsafe fn CurrentHasKeyboardFocus(&self)->ProviderResult<Bool>{self.value(12,Bool(true))}
}
#[path="privacy_before.rs"]mod privacy_before;
#[path="privacy_after.rs"]mod privacy;
#[path="before.rs"]mod before;
#[path="after.rs"]mod after;
type Row=(IUIAutomationElement,String,usize,Option<usize>);
fn units(s:&str)->Vec<u16>{s.encode_utf16().collect()}
fn provider(name:Vec<u16>,id:Vec<u16>,password:bool,fail:u16)->IUIAutomationElement{
 IUIAutomationElement::new([name,units("кнопка \"type"),id,units("Class\0\"\""),units("framework😀")],password,fail)
}
fn compare(rows:&[Row],view:&str,stop:Option<&str>)->Vec<u8>{
 for (e,..) in rows{e.0.trace.set(0)}
 let a=before::encode(&before::prepare(rows),view,stop).unwrap();
 let calls_a=rows.iter().map(|(e,..)|e.0.trace.get()).collect::<Vec<_>>();
 for(e,..)in rows{e.0.trace.set(0);}
 let b=after::encode(&after::prepare(rows),view,stop).unwrap();
 let calls_b=rows.iter().map(|(e,..)|e.0.trace.get()).collect::<Vec<_>>();
 assert_eq!(calls_a,calls_b);assert_eq!(a,b);
 b
}
fn controls(){
 let names=[vec![],units("PRIVATE_person"),units("имя\0😀"),vec![0xd800],vec![0xdc00,0xd800],units(&"x".repeat(4097))];
 let mut cases=0;
 for name in &names{for id in &names{for password in [false,true]{
   for fail in [0,1,2,4,8,16,32,64,128,256,512,1024,2048,4095]{
     let e=provider(name.clone(),id.clone(),password,fail);
     let rows=[(e,"0/1".into(),1,Some(0))];
     let bytes=compare(&rows,"control",Some("time_budget"));
     let report:Value=serde_json::from_slice(&bytes).unwrap();
     let result_name=if password&&fail&1==0 {json!("[private]")}else if fail&2!=0{Value::Null}else if name.is_empty(){json!("")}else{json!("[private]")};
     let result_id=if fail&64!=0{Value::Null}else if id.is_empty(){json!("")}else{json!("[private]")};
     assert_eq!(report["nodes"][0]["name"],result_name);assert_eq!(report["nodes"][0]["automation_id"],result_id);
     assert!(!String::from_utf8_lossy(&bytes).contains("PRIVATE_person"));
     cases+=1;
   }
 }}}
 for view in ["raw","content","control"]{for stop in [None,Some("node_budget"),Some("depth_budget"),Some("time_budget")]{
   compare(&[],view,stop);cases+=1;
 }}
 // Separate shared masking regression: original Value sanitizer vs patched Value sanitizer.
 for value in [Value::Null,json!(""),json!("PRIVATE_person"),json!(7),json!({"n":1}),json!([])]{
   let mut a=json!({"window_title":value,"nodes":[{"name":value,"automation_id":value}],"matches":[{"name":value,"automation_id":value}],"error":"private@fixture"});
   let mut b=a.clone();privacy_before::sanitize_uia_report(&mut a);privacy::sanitize_uia_report(&mut b);assert_eq!(a,b);cases+=1;
 }
 println!("# {cases} actual source byte-equality / sanitizer controls and identical getter traces");
}
#[repr(C)]struct Timespec{sec:std::ffi::c_long,nsec:std::ffi::c_long}
unsafe extern "C"{fn clock_gettime(clock:std::ffi::c_int,ts:*mut Timespec)->std::ffi::c_int;}
fn cpu_ns()->u64{let mut v=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut v)},0);v.sec as u64*1_000_000_000+v.nsec as u64}
fn measure(f:impl FnOnce()->Vec<u8>)->[u64;5]{
 let(c,b,l)=(CALLS.load(Relaxed),BYTES.load(Relaxed),LIVE.load(Relaxed));PEAK.store(l,Relaxed);
 let cpu=cpu_ns();let now=Instant::now();
 let out=std::hint::black_box(f());
 let stats=[now.elapsed().as_nanos()as u64,cpu_ns()-cpu,(CALLS.load(Relaxed)-c)as u64,(BYTES.load(Relaxed)-b)as u64,PEAK.load(Relaxed).saturating_sub(l)as u64];
 drop(out);assert_eq!(LIVE.load(Relaxed),l);
 stats
}
fn reset(rows:&[Row]){for(e,..)in rows{e.0.trace.set(0);}}
fn bench(){
 println!("nodes,label_units,scope,output_bytes,old_elapsed_p50_ns,new_elapsed_p50_ns,old_elapsed_p95_ns,new_elapsed_p95_ns,old_cpu_p50_ns,new_cpu_p50_ns,old_cpu_p95_ns,new_cpu_p95_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes,old_peak_additional_live_heap,new_peak_additional_live_heap");
 for (n,len) in [(1,32),(32,64),(1024,64),(20000,64),(1024,2048)]{
  let rows=(0..n).map(|i|{
    let name=if i%17==0{vec![]}else{units(&"P".repeat(len))};
    let id=if i%19==0{vec![]}else{units(&"X".repeat(len))};
    (provider(name,id,i%31==0,if i%13==0{16}else{0}),format!("0/{i}"),1,Some(0))
  }).collect::<Vec<_>>();
  let size=compare(&rows,"raw",None).len();
  let old=before::prepare(&rows);let new=after::prepare(&rows);
  for scope in ["capture_encode","encode_only"]{
    let (mut a,mut b)=(Vec::new(),Vec::new());
    let f=||if scope=="capture_encode"{before::encode(&before::prepare(&rows),"raw",None).unwrap()}else{before::encode(&old,"raw",None).unwrap()};
    let g=||if scope=="capture_encode"{after::encode(&after::prepare(&rows),"raw",None).unwrap()}else{after::encode(&new,"raw",None).unwrap()};
    for i in 0..33{
      let (x,y)=if i%2==0{reset(&rows);let x=measure(f);reset(&rows);(x,measure(g))}
       else{reset(&rows);let y=measure(g);reset(&rows);(measure(f),y)};
      a.push(x);b.push(y);
    }
    print!("{n},{len},{scope},{size}");
    for k in 0..5{a.sort_by_key(|r|r[k]);b.sort_by_key(|r|r[k]);print!(",{},{}",a[16][k],b[16][k]);if k<2{print!(",{},{}",a[31][k],b[31][k]);}}
    println!();
  }
 }
}
fn main(){controls();bench();}
