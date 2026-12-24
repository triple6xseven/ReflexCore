#![allow(non_snake_case)]
use serde_json::{json,Value};
use std::{alloc::{GlobalAlloc, Layout,System},sync::atomic::{AtomicUsize,Ordering::Relaxed},time::Instant,
 cell::Cell,fmt::{self,Write},ops::Deref};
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
// Provider shim borrows immutable fixture UTF-16. Display mirrors exact windows-strings
// 0.5.1 BSTR / Decode implementation (char::decode_utf16, U+FFFD on error).
struct Wide<'a>(&'a [u16]);
impl Deref for Wide<'_>{type Target=[u16];fn deref(&self)->&[u16]{self.0}}
impl fmt::Display for Wide<'_>{
 fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{
  for c in char::decode_utf16(self.0.iter().copied()){f.write_char(c.unwrap_or(char::REPLACEMENT_CHARACTER))?;}Ok(())
 }
}
struct IUIAutomationElement{
 id:Vec<u16>,name:Vec<u16>,kind:Vec<u16>,fail:u8,calls:Cell<u32>,
}
impl IUIAutomationElement{
 fn new(id:Vec<u16>,name:Vec<u16>,kind:Vec<u16>,fail:u8)->Self{Self{id,name,kind,fail,calls:Cell::new(0)}}
 fn get<'a>(&'a self,field:u8,value:&'a[u16])->Result<Wide<'a>,()>{
  self.calls.set(self.calls.get()*4+field as u32);
  if self.fail&(1<<(field-1))!=0{Err(())}else{Ok(Wide(value))}
 }
 unsafe fn CurrentAutomationId(&self)->Result<Wide<'_>,()>{self.get(1,&self.id)}
 unsafe fn CurrentName(&self)->Result<Wide<'_>,()>{self.get(2,&self.name)}
 unsafe fn CurrentLocalizedControlType(&self)->Result<Wide<'_>,()>{self.get(3,&self.kind)}
}
#[path="before.rs"]mod before;
#[path="after.rs"]mod after;
fn units(s:&str)->Vec<u16>{s.encode_utf16().collect()}
fn check(e:&IUIAutomationElement,path:&str,req:&Value){
 e.calls.set(0);let a=before::check(e,path,req);let trace=e.calls.get();
 e.calls.set(0);let b=after::check(e,path,req);
 assert_eq!((a,trace),(b,e.calls.get()),"req={req}, path={path}, UTF16={:?}",e.name);
}
fn controls(){
 let names=["","Name","NAME","name","КНОПКА","кнопка","ΟΣ","ος","οσ","ΣΣ","σς",
 "İ","i\u{307}","I","K","k","ẞ","ß","SS","a\0b","😀","𝔘","é","e\u{301}","\u{fffd}","a\u{fffd}b"];
 let mut wide=names.iter().map(|s|units(s)).collect::<Vec<_>>();
 wide.extend([vec![0xd800],vec![0xdc00],vec![0xd800,0xd800],vec![0xd800,65,0xdc00],vec![0xd83d,0xde00],
 vec![65,0xd800,66],vec![0xffff,0x0],vec![0xd800,0xdc00]]);
 let mut cases=0;
 for v in &wide{for want in names{
   for fail in 0..8 {
     let e=IUIAutomationElement::new(v.clone(),v.clone(),v.clone(),fail);
     for req in [json!({"automation_id":want}),json!({"name":want}),json!({"kind":want}),
      json!({"automation_id":want,"name":want,"kind":want}),json!({"path":"0/1","automation_id":want,"name":want,"kind":want}),
      json!({"path":"other","automation_id":want,"name":want,"kind":want}),json!({"automation_id":0,"name":null,"kind":[]})]{
       check(&e,"0/1",&req);cases+=1;
     }
   }
 }}
 // Random UTF-16, including malformed pairs, contextual sigma and ASCII.
 let mut seed=0x5EEDABCDEFu64;
 let mut rnd=||{seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);(seed>>32)as u32};
 for _ in 0..8192{
   let n=(rnd()%14)as usize;
   let actual=(0..n).map(|_|match rnd()%4{0=> (rnd()%128)as u16,1=>0xd800+(rnd()%0x800)as u16,2=>0x390+(rnd()%0x40)as u16,_=>rnd()as u16}).collect::<Vec<_>>();
   let display=Wide(&actual).to_string();
   let request=if rnd()%2==0{display.to_lowercase()}else{display.clone()};
   let e=IUIAutomationElement::new(actual.clone(),actual.clone(),actual,0);
   for req in [json!({"automation_id":display}),json!({"name":request}),json!({"kind":request}),
    json!({"name":format!("x{request}")}),json!({"name":request,"kind":"wrong"})] {check(&e,"0",&req);cases+=1;}
 }
 // Read fresh actual values for two calls with same selector.
 let req=json!({"name":"Match"});let mut item=IUIAutomationElement::new(vec![],units("match"),vec![],0);
 assert_eq!(after::recheck(&mut item,&req),(true,false));
 println!("# {cases} exact bool and ordered provider-getter comparisons, plus live value change");
}
#[repr(C)]struct Timespec{sec:std::ffi::c_long,nsec:std::ffi::c_long}
unsafe extern "C"{fn clock_gettime(clock:std::ffi::c_int,ts:*mut Timespec)->std::ffi::c_int;}
fn cpu_ns()->u64{let mut v=Timespec{sec:0,nsec:0};assert_eq!(unsafe{clock_gettime(2,&mut v)},0);v.sec as u64*1_000_000_000+v.nsec as u64}
type Scan=fn(&Value,&[(IUIAutomationElement,String)])->usize;
fn measure(f:Scan,req:&Value,nodes:&[(IUIAutomationElement,String)])->([u64;5],usize,u64){
 for(e,_)in nodes{e.calls.set(0);}
 let(c,b,l)=(CALLS.load(Relaxed),BYTES.load(Relaxed),LIVE.load(Relaxed));PEAK.store(l,Relaxed);
 let cpu=cpu_ns();let now=Instant::now();
 let hits=std::hint::black_box(f(std::hint::black_box(req),std::hint::black_box(nodes)));
 let stats=[now.elapsed().as_nanos()as u64,cpu_ns()-cpu,(CALLS.load(Relaxed)-c)as u64,(BYTES.load(Relaxed)-b)as u64,PEAK.load(Relaxed).saturating_sub(l)as u64];
 assert_eq!(LIVE.load(Relaxed),l);
 let trace=nodes.iter().fold(0u64,|acc,(e,_)|acc.wrapping_mul(31).wrapping_add(e.calls.get() as u64));
 (stats,hits,trace)
}
fn bench(){
 println!("nodes,workload,old_p50_ns,new_p50_ns,old_p95_ns,new_p95_ns,old_cpu_p50_ns,new_cpu_p50_ns,old_cpu_p95_ns,new_cpu_p95_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes,old_peak_additional_live_heap,new_peak_additional_live_heap");
 for n in [1,32,1024,8192]{for kind in ["ascii_name_miss","ascii_kind_miss","exact_id_miss","unicode_name_miss","path_miss"]{
  let req=match kind {
   "ascii_name_miss"=>json!({"name":"Owned input field","kind":"Edit"}),
   "ascii_kind_miss"=>json!({"name":"Owned input field","kind":"Edit"}),
   "exact_id_miss"=>json!({"automation_id":"fixture-input","name":"Owned input field"}),
   "unicode_name_miss"=>json!({"name":"Выбранный элемент","kind":"Кнопка"}),
   _=>json!({"path":"0/999999","name":"Owned input field","kind":"Edit"})
  };
  let nodes=(0..n).map(|i|{
    let (id,name,ty)=match kind{
     "ascii_name_miss"=>("fixture-input",if i==n-1{"Owned input field"}else{"Other field"},"Edit"),
     "ascii_kind_miss"=>("fixture-input","OWNED INPUT FIELD",if i==n-1{"Edit"}else{"Button"}),
     "exact_id_miss"=>(if i==n-1{"fixture-input"}else{"other-id"},"Owned input field","Edit"),
     "unicode_name_miss"=>("fixture-input",if i==n-1{"ВЫБРАННЫЙ ЭЛЕМЕНТ"}else{"Другая строка"},"Кнопка"),
     _=>("fixture-input","Owned input field","Edit")
    };
    (IUIAutomationElement::new(units(id),units(name),units(ty),0),format!("0/{i}"))
  }).collect::<Vec<_>>();
  let (mut a,mut b)=(Vec::new(),Vec::new());
  for i in 0..65 {
    let(old,new)=if i%2==0{(measure(before::scan,&req,&nodes),measure(after::scan,&req,&nodes))}
     else{let x=measure(after::scan,&req,&nodes);(measure(before::scan,&req,&nodes),x)};
    assert_eq!((old.1,old.2),(new.1,new.2));assert_eq!(old.1,(kind!="path_miss")as usize);
    a.push(old.0);b.push(new.0);
  }
  print!("{n},{kind}");
  for k in 0..5{a.sort_by_key(|r|r[k]);b.sort_by_key(|r|r[k]);print!(",{},{}",a[32][k],b[32][k]);if k<2{print!(",{},{}",a[61][k],b[61][k]);}}
  println!();
 }}
}

fn adverse(){
 println!("nodes,scenario,old_cpu_p50_ns,new_cpu_p50_ns,old_allocations,new_allocations,old_cumulative_bytes,new_cumulative_bytes");
 for n in [1,32,8192]{for kind in ["unicode_path_miss","unicode_id_miss","mixed_getter_error","ascii_match_kelvin"]{
    let req=match kind {
        "unicode_path_miss"=>json!({"path":"not-there","name":"Выбранный элемент","kind":"Кнопка"}),
        "unicode_id_miss"=>json!({"automation_id":"different-id","name":"Выбранный элемент","kind":"Кнопка"}),
        "mixed_getter_error"=>json!({"automation_id":"id","name":"ΚKΟΣ","kind":"Кнопка"}),
        _=>json!({"name":"K","kind":"EDIT"}),
    };
    let nodes=(0..n).map(|i|{
        let fail=if kind=="mixed_getter_error"{(i%8)as u8}else{0};
        (IUIAutomationElement::new(units("id"),units(if kind=="ascii_match_kelvin"{"K"}else{"ΚKΟΣ"}),units(if kind=="ascii_match_kelvin"{"edit"}else{"Кнопка"}),fail),format!("0/{i}"))
    }).collect::<Vec<_>>();
    let mut before_s=Vec::new();let mut after_s=Vec::new();
    for i in 0..41{
      let (a,b)=if i%2==0{(measure(before::scan,&req,&nodes),measure(after::scan,&req,&nodes))}
       else{let b=measure(after::scan,&req,&nodes);(measure(before::scan,&req,&nodes),b)};
      assert_eq!((a.1,a.2),(b.1,b.2));
      before_s.push(a.0);after_s.push(b.0);
    }
    print!("{n},{kind}");
    for k in [1,2,3]{before_s.sort_by_key(|r|r[k]);after_s.sort_by_key(|r|r[k]);print!(",{},{}",before_s[20][k],after_s[20][k]);}
    println!();
 }}
}
fn main(){controls();adverse();}
